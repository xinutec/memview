import { Component, computed, inject, signal } from '@angular/core';
import { MAT_BOTTOM_SHEET_DATA } from '@angular/material/bottom-sheet';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import type { Sheets } from '@xinutec/ui-scaffold';

import { type Agent, ConsoleApi } from './console-api';
import { DiffView } from './diff-view';
import { reason } from './errors';
import { type Assumed, type Change, type Printed, type ToolCall, pending } from './models';
import { PrintedView } from './printed-view';
import { change } from './session-store';
import { StepsView } from './steps-view';

/** What the sheet is opened with. */
export interface About {
  readonly session: string;
  /** As it was written. */
  readonly command: string;
  /** None for a command that is not a call, as one that asks for a password. */
  readonly call?: string;
  /** Whose call it is, where it is not the session's own. */
  readonly agent?: Agent;
  /** What the session said the command is for. */
  readonly purpose?: string;
  /** What the call changed in the files it writes, or will, as the reader predicts it. */
  readonly hunks?: readonly Change[];
  /** The files did not end up as predicted. */
  readonly diverged?: boolean;
  /** It waits to be allowed, so nothing of it ran. */
  readonly waits?: boolean;
}

/** Open the sheet of a `Bash` call. */
export function openCommand(sheets: Sheets, session: string, made: ToolCall, agent?: Agent): void {
  const { does, hunks, diverged, call } = made;
  if (does?.kind !== 'bash') return;
  const { command, description: purpose } = does;
  const waits = pending(made);
  const data: About = { session, command, call, agent, purpose, hunks, diverged, waits };
  sheets.open(CommandSheet, { data, panelClass: 'session-sheet' });
}

/**
 * One `Bash` command: what it changed, its steps with what came of each, and behind a
 * button all of its shell code. Nothing here can run anything.
 */
@Component({
  selector: 'app-command-sheet',
  templateUrl: './command-sheet.html',
  styleUrl: './command-sheet.scss',
  imports: [DiffView, MatButtonModule, MatIconModule, MatProgressBarModule, PrintedView, StepsView],
})
export class CommandSheet {
  protected readonly about = inject<About>(MAT_BOTTOM_SHEET_DATA);

  /** What it did and printed, or why that could not be read. */
  private readonly answer = signal<{ printed: Printed } | { wrong: string } | undefined>(undefined);
  protected readonly printed = computed(() => {
    const answer = this.answer();
    return answer && 'printed' in answer ? answer.printed : undefined;
  });
  protected readonly unprinted = computed(() => {
    const answer = this.answer();
    return answer && 'wrong' in answer ? answer.wrong : undefined;
  });
  /** Whether it can be told in steps: the reader knows some command of it. */
  protected readonly told = computed(
    () => this.printed()?.parts.some((part) => part.by.length) ?? false,
  );

  protected readonly asked = signal(false);
  /** Whether the shell code is drawn: when asked for, and where it is all there is. */
  protected readonly shell = computed(
    () =>
      this.asked() || !this.about.call || !!this.unprinted() || (!!this.printed() && !this.told()),
  );

  constructor() {
    const { session, call, agent } = this.about;
    const api = inject(ConsoleApi);
    if (!call) return;
    api.printed(session, call, agent).subscribe({
      next: (printed) => this.answer.set({ printed }),
      error: (wrong) => this.answer.set({ wrong: reason(wrong) }),
    });
  }

  /** What it changed, as the runner has it; where that has nothing, as the command says. */
  private readonly changes = computed<readonly Change[]>(
    () => this.about.hunks ?? this.printed()?.edits.map(change) ?? [],
  );
  protected readonly unseen = computed(() => !this.about.hunks && this.changes().length > 0);

  /** The changes as diffs, each file named once above its first. */
  protected readonly edits = computed(() => {
    const changes = this.changes();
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
