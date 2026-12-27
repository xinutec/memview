import { Component, computed, input, numberAttribute, signal } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { RouterLink } from '@angular/router';
import { scaffoldTitle } from '@xinutec/ui-scaffold';

import { Clock } from './clock';
import { actKey, byRepository, byWeight, kept, keyOf, many, placed, said, standings } from './did';
import { toldOf } from './did-told';

/** How many rows a part shows before the rest are asked for. */
const ROWS = 5;
/** How many of the things one act was done to a row names. */
const NAMED = 4;

const ICON = { passed: 'check', failed: 'close', unread: 'question_mark' } as const;
const SAID = { passed: 'passed', failed: 'failed', unread: 'not read' } as const;

/**
 * What was done for one message: the files that changed, the checks that ran and
 * how each came out, and what was done outside the files. A row opens the calls
 * behind it — [[DidPartView]].
 */
@Component({
  selector: 'app-did-view',
  templateUrl: './did-view.html',
  styleUrl: './did-view.scss',
  imports: [Clock, MatIconModule, MatProgressBarModule, RouterLink],
})
export class DidView {
  readonly id = input.required<string>();
  /** The byte the message begins at. */
  readonly at = input.required({ transform: numberAttribute });

  private readonly read = toldOf(this.id, this.at);
  protected readonly trouble = this.read.trouble;
  protected readonly did = this.read.did;
  /** The parts shown whole. */
  private readonly whole = signal<ReadonlySet<string>>(new Set());

  protected readonly files = computed(() =>
    byRepository(this.did()?.changed ?? []).map((file) => ({ file, ...placed(file) })),
  );
  protected readonly tally = computed(() => {
    const files = kept(this.did()?.changed ?? []);
    return {
      files: many(files.length, 'file'),
      added: files.reduce((sum, file) => sum + file.added, 0),
      removed: files.reduce((sum, file) => sum + file.removed, 0),
    };
  });
  protected readonly checks = computed(() =>
    standings(this.did()?.checked ?? []).map((one) => ({
      ...one,
      key: keyOf(one.check),
      about: [one.check.repo, one.says].filter(Boolean).join(' · '),
      icon: ICON[one.stand],
      said: SAID[one.stand],
    })),
  );
  protected readonly commits = computed(() => this.did()?.commits ?? []);
  protected readonly acts = computed(() =>
    byWeight(this.did()?.outside ?? []).map((act) => {
      const times = act.calls.length - act.failed;
      const did = times > Math.max(1, act.on.length) ? `${times} times` : '';
      const lost = act.failed ? `${act.failed} ${act.failed === 1 ? 'try' : 'tries'} failed` : '';
      const more = act.on.length - NAMED;
      const on = said(act.on.slice(0, NAMED).join(', '), more > 0 ? `and ${more} more` : '');
      return {
        key: actKey(act),
        said: said(act.did, on, act.at),
        times: [did, lost].filter(Boolean).join(', '),
      };
    }),
  );
  protected readonly nothing = computed(
    () =>
      !this.files().length &&
      !this.checks().length &&
      !this.commits().length &&
      !this.acts().length,
  );

  constructor() {
    scaffoldTitle(() => this.did()?.said ?? 'what was done');
  }

  /** The first rows of a part, or all of them once asked for. */
  protected shown<T>(part: string, rows: readonly T[]): readonly T[] {
    return this.whole().has(part) ? rows : rows.slice(0, ROWS);
  }

  protected rest(part: string, rows: readonly unknown[]): number {
    return this.whole().has(part) ? 0 : Math.max(0, rows.length - ROWS);
  }

  protected all(part: string): void {
    this.whole.update((whole) => new Set(whole).add(part));
  }
}
