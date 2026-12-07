import { Component, computed, effect, input, signal } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';

import { clock } from './clock';

/**
 * What to tell the reader about the link to the runner. Never two at once — see
 * [[notice]] for the ranking.
 *
 * Not a place for "this is a kept copy": that is a fact about what is on screen
 * rather than about the link, and a dropped stream would outrank it.
 */
export type Notice =
  /** Something the reader pressed failed. Said on the press: they are watching. */
  | { readonly kind: 'acting'; readonly what: string }
  /**
   * The runner has stopped answering the poll, or answers it with an error. See
   * [[Roster]]. `since` when there is no answer at all, with when it last
   * answered if it had: all a client can know, which names no device and no cause.
   */
  | {
      readonly kind: 'runner';
      readonly what: string;
      readonly since?: number;
      readonly answered?: number;
      /** When it is next asked, in epoch milliseconds — see [[Link]]. */
      readonly again?: number;
    }
  /**
   * This conversation's stream has stopped arriving. See [[SessionStore]].
   * `again` is when it is next asked for, in epoch milliseconds.
   */
  | { readonly kind: 'stream'; readonly again?: number };

/**
 * The one thing worth saying, of everything that might be. An action the reader
 * just took beats a state, being the one they caused; the runner beats the
 * stream, a stopped stream being what an unreachable runner looks like.
 */
export function notice(from: {
  readonly acting: string;
  readonly runner: Notice | undefined;
  readonly stream?: Notice | undefined;
}): Notice | undefined {
  if (from.acting) return { kind: 'acting', what: from.acting };
  return from.runner ?? from.stream;
}

/** A notice as it reads on screen. */
export interface Worded {
  readonly icon: string;
  /** A state named in bold, for a notice that carries no message of its own. */
  readonly lead?: string;
  readonly what: string;
  /** Not an error: the transcript is behind, and that mends itself. */
  readonly quiet?: true;
}

export function worded(notice: Notice, now: number = Date.now()): Worded {
  switch (notice.kind) {
    case 'acting':
      return { icon: 'error_outline', what: notice.what };
    case 'runner':
      if (notice.since === undefined) return { icon: 'error_outline', what: notice.what };
      return {
        icon: 'cloud_off',
        // To the second: a stretch most often begins within a minute of the answer.
        lead: `No answer from the runner since ${clock(notice.since, new Date(), true)}.`,
        what: (notice.answered === undefined
          ? []
          : [`It last answered at ${clock(notice.answered, new Date(), true)}.`]
        )
          .concat(trying(notice.again, now))
          .join(' '),
      };
    case 'stream':
      return {
        icon: 'cloud_off',
        lead: 'Not live.',
        what: ['The stream dropped, so anything said since is not below yet.']
          .concat(trying(notice.again, now))
          .join(' '),
        quiet: true,
      };
  }
}

/** When the next attempt is made, in whole seconds still to go. */
function trying(again: number | undefined, now: number): string[] {
  if (again === undefined) return [];
  const left = Math.ceil((again - now) / 1000);
  // Nothing while the attempt is being made: there is no wait to tell of.
  return left > 0 ? [`Trying again in ${left}s.`] : [];
}

/** The one banner. Angular Material has none, so this is the card, done once. */
@Component({
  selector: 'app-notice',
  imports: [MatIconModule],
  templateUrl: './notice.html',
  styleUrl: './notice.scss',
})
export class NoticeBar {
  readonly notice = input.required<Notice>();
  /** The time, kept only while what is said counts down. */
  private readonly now = signal(Date.now());
  protected readonly said = computed(() => worded(this.notice(), this.now()));

  constructor() {
    effect((done) => {
      const notice = this.notice();
      if (notice.kind === 'acting' || notice.again === undefined) return;
      this.now.set(Date.now());
      const ticking = setInterval(() => this.now.set(Date.now()), 1000);
      done(() => clearInterval(ticking));
    });
  }
}
