import { NgTemplateOutlet } from '@angular/common';
import { Component, computed, inject, signal } from '@angular/core';
import { MAT_BOTTOM_SHEET_DATA } from '@angular/material/bottom-sheet';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import type { Sheets } from '@xinutec/ui-scaffold';

import { ConsoleApi } from './console-api';
import { DiffView } from './diff-view';
import {
  type Assumed,
  type Change,
  type Line,
  type Parsed,
  type Printed,
  type ToolCall,
} from './models';
import { reason } from './errors';
import { gather, ranged, segments } from './loops';
import { PrintedView } from './printed-view';
import { StepsView } from './steps-view';

/** What the sheet is opened with: the command as it was written, and how its
 *  call turned out. */
export interface About {
  readonly session: string;
  readonly command: string;
  /** Its id, where the session's own transcript has it. */
  readonly call?: string;
  /** What the session said the command is for. */
  readonly purpose?: string;
  /** `undefined` while the call is still running — see [[ConsoleApi.parse]]. */
  readonly ok?: boolean;
  /** What the call will change in the files it writes, as the reader predicts it. */
  readonly hunks?: readonly Change[];
  /** The files did not end up as predicted. */
  readonly diverged?: boolean;
}

/** Open the sheet of a `Bash` call. */
export function openCommand(sheets: Sheets, session: string, call: ToolCall): void {
  const { does, ok, hunks, diverged, call: id } = call;
  if (does?.kind !== 'bash') return;
  const { command, description: purpose } = does;
  const data: About = { session, command, call: id, purpose, ok, hunks, diverged };
  sheets.open(ParseSheet, { data, panelClass: 'session-sheet' });
}

/**
 * How deeply a step may be indented before indenting stops helping: a phone is
 * 412px wide, the words are monospace, and the corpus nests twice at most.
 * Depth past that moves to the label.
 */
const DEEPEST_INDENT = 3;

/**
 * One `Bash` command, as written and as read. The raw text is above the parse,
 * not behind a switch: the interesting failures are commands that parse
 * perfectly and still attribute nothing, which takes both halves at once.
 * Nothing here can run anything.
 */
@Component({
  selector: 'app-parse-sheet',
  templateUrl: './parse-sheet.html',
  styleUrl: './parse-sheet.scss',
  imports: [
    DiffView,
    MatButtonModule,
    MatIconModule,
    MatProgressBarModule,
    NgTemplateOutlet,
    PrintedView,
    StepsView,
  ],
})
export class ParseSheet {
  private api = inject(ConsoleApi);
  protected readonly about = inject<About>(MAT_BOTTOM_SHEET_DATA);

  protected readonly parsed = signal<Parsed | undefined>(undefined);
  /**
   * Why the parse could not be fetched — distinct from a command the parser could
   * not read, which is [[Parsed.error]] and an answer.
   */
  protected readonly trouble = signal<string | undefined>(undefined);
  /** What it did and printed. */
  protected readonly printed = signal<Printed | undefined>(undefined);
  /** Why that could not be read. */
  protected readonly unprinted = signal<string | undefined>(undefined);
  /** Whether the shell code is drawn too: all there is where the steps are not told. */
  protected readonly shell = signal(false);

  constructor() {
    const { session, call } = this.about;
    // An agent's call is in a transcript of its own.
    if (!call) {
      this.open();
      return;
    }
    this.api.printed(session, call).subscribe({
      next: (printed) => {
        if (printed.parts.some((part) => part.by.length)) this.printed.set(printed);
        else this.open();
      },
      error: (wrong) => {
        this.unprinted.set(reason(wrong));
        this.open();
      },
    });
  }

  protected open(): void {
    const { session, command, ok } = this.about;
    this.shell.set(true);
    this.trouble.set(undefined);
    this.api.parse(session, command, ok).subscribe({
      next: (parsed) => this.parsed.set(parsed),
      error: (wrong) => this.trouble.set(reason(wrong)),
    });
  }

  /**
   * What the reader predicted the command would change, as diffs, each file named
   * once above its first.
   */
  protected readonly edits = computed(() => {
    const changes: readonly Change[] = this.about.hunks ?? [];
    return changes.map((change, at) => {
      const file = change.path.split('/').at(-1) ?? change.path;
      const before = changes[at - 1];
      const named = before?.path !== change.path;
      const alternative = change.alternative;
      return {
        change,
        named,
        file,
        assumption: change.assumed && assumption(change.assumed),
        // Above the first hunk of each alternative: each is a whole outcome.
        outcome:
          alternative &&
          (named || before?.alternative?.at !== alternative.at) &&
          `Outcome ${alternative.at} of ${alternative.of}: which arm of an if runs is not known.`,
        folder: change.path.slice(0, -file.length),
      };
    });
  });

  /** Whether a prediction drawn here assumed an unknown program left its file alone. */
  protected readonly conditional = computed(() =>
    (this.about.hunks ?? []).some((change) => change.assumed),
  );

  /** The steps, each run-out loop drawn as its body once. */
  protected readonly gathered = computed(() => gather(this.parsed()?.steps ?? []));

  protected readonly segments = segments;
  protected readonly ranged = ranged;

  protected indent(step: Line): number {
    return Math.min(step.depth, DEEPEST_INDENT);
  }

  /**
   * The words, rejoined: what is shown is the argv after expansion, which exists
   * as text nowhere else.
   */
  protected words(step: Line): string {
    return step.argv.join(' ');
  }

  /**
   * The one line of context every relative path depends on, from the first step
   * that names a directory; rows whose directory differs say so themselves.
   */
  protected readonly against = computed(() => this.parsed()?.steps.find((s) => s.cwd)?.cwd);

  /** Whether this step resolved against somewhere other than the sheet's own
   *  heading — a `cd`, a subshell, or a directory that became unknowable. */
  protected moved(step: Line): boolean {
    return step.cwd !== this.against();
  }

  /**
   * What to say about a condition, in the fewest words. `always` is most of the
   * corpus and gets no label, so the two that matter stand out.
   */
  protected condition(step: Line): string | undefined {
    if (step.reached === 'on-success') return 'only if what precedes it worked';
    if (step.reached === 'sometimes') return 'sometimes — the text cannot say when';
    return undefined;
  }

  /**
   * The concept's sentence with each path cut to its leaf; here, not in
   * `describe`, as the use row and the footer already show the path. A token at a
   * time, so a greedy match cannot eat the words between paths.
   *
   * Wrong for a locus (`under /var/log` would become `under log`), and safe only
   * while `subjects_or_refuse` keeps `Subject::Located` and `Subject::Bounded`
   * from reaching `describe`.
   */
  protected concise(concept: string): string {
    return concept
      .split(' ')
      .map((word) => {
        const cut = word.lastIndexOf('/');
        // Not a path, or a trailing slash whose leaf would be nothing.
        return cut <= 0 || cut === word.length - 1 ? word : word.slice(cut + 1);
      })
      .join(' ');
  }

  /** How many uses the whole parse found, for the summary line. */
  protected readonly counted = computed(() => {
    const uses = (this.parsed()?.steps ?? []).flatMap((step) => step.uses ?? []);
    return {
      steps: this.parsed()?.steps.length ?? 0,
      reads: uses.filter((used) => !used.write).length,
      writes: uses.filter((used) => used.write).length,
      /**
       * Counted, not filtered: a use the outcome cannot confirm is the most
       * interesting row on the sheet.
       */
      unproven: uses.filter((used) => !used.certain).length,
    };
  });
}

/** The condition a prediction holds on, as a sentence. */
function assumption(assumed: Assumed): string {
  const named = (programs: readonly string[]) => new Intl.ListFormat('en').format(programs);
  const before = assumed.before.length
    ? `${named(assumed.before)}, run before, did not change what it was made from`
    : undefined;
  const after = assumed.after.length
    ? `${named(assumed.after)}, run after, left it alone`
    : undefined;
  return `If ${[before, after].filter(Boolean).join(', and ')}.`;
}
