import { HttpErrorResponse } from '@angular/common/http';
import { Injectable, inject, signal } from '@angular/core';

import { ConsoleApi } from './console-api';
import { reason } from './errors';
import { Local } from './local';
import type { Overview } from './models';
import { Link } from '@xinutec/ui-scaffold';
import { Patience } from './patience';
import { Reach } from './reach';
import { Updates } from './updates';

/** How often the runner is asked what it is holding, while it answers. */
const EVERY_MS = 5000;

/** How often the answer is kept for the next start, at most. */
const KEEP_EVERY_MS = 30_000;

/**
 * What the runner is holding, polled once for the whole app. One poll, not one
 * per view: two timers drift apart, and a poll per visit multiplies. A view reads
 * this; a per-view subscription can land after the view is gone.
 */
@Injectable({ providedIn: 'root' })
export class Roster {
  private api = inject(ConsoleApi);
  private updates = inject(Updates);
  /** How patient the banner is. Its own, because there is exactly one poll. */
  private readonly patience = new Patience();

  private store = inject(Local);
  private reach = inject(Reach);
  private link = inject(Link);
  private keptAt = 0;

  /** The last answer, or before the first one the answer this phone kept, if any. */
  readonly state = signal<Overview | undefined>(undefined);

  /** [state] is this phone's copy, and the runner has not answered since starting. */
  readonly kept = signal(false);

  /**
   * Why the runner cannot be reached, once it has been silent long enough to be
   * worth saying — see [[Patience]].
   */
  readonly notice = this.patience.worth;

  private stop?: () => void;
  private readers = 0;

  constructor() {
    void this.revive();
  }

  /** The list as last seen, at once: the runner's answer replaces it. */
  private async revive(): Promise<void> {
    const stored: unknown = await this.store.get('kept-state');
    if (this.state() !== undefined || !drawable(stored)) return;
    this.state.set(stored);
    this.kept.set(true);
  }

  /**
   * Start reading, and stop when the returned function is called. Counted: both
   * views are alive for the moment a route change overlaps them.
   */
  follow(): () => void {
    this.readers += 1;
    // Asked at once by a second reader too: it arrives wanting the latest.
    if (this.stop) this.ask();
    this.stop ??= this.link.repeat(EVERY_MS, () => this.ask());
    let stopped = false;
    return () => {
      if (stopped) return;
      stopped = true;
      this.readers -= 1;
      if (this.readers > 0) return;
      this.stop?.();
      this.stop = undefined;
    };
  }

  private ask(): void {
    this.api.state().subscribe({
      next: (state) => {
        this.state.set(state);
        this.kept.set(false);
        if (Date.now() - this.keptAt > KEEP_EVERY_MS) {
          this.keptAt = Date.now();
          void this.store.set('kept-state', state);
        }
        this.updates.saw(state.bundle);
        this.patience.right();
        void this.reach.answered();
      },
      error: (err: unknown) => {
        // An answer that is an error is the runner speaking; only silence is a
        // stretch without one — see [[Reach]].
        if (!(err instanceof HttpErrorResponse) || err.status !== 0) {
          this.patience.wrong({ kind: 'runner', what: reason(err) });
          return;
        }
        const now = Date.now();
        const stretch = this.reach.stretch();
        void this.reach.unanswered(now);
        this.patience.wrong({
          kind: 'runner',
          what: reason(err),
          since: stretch?.first_failure ?? now,
          again: this.link.again(),
          ...(stretch?.last_answer !== undefined && { answered: stretch.last_answer }),
        });
      },
    });
  }
}

/**
 * Whether a stored answer can be drawn. Checked as far as the list reads it,
 * not cast: storage outlives the build that wrote it.
 */
function drawable(value: unknown): value is Overview {
  if (typeof value !== 'object' || value === null || !('sessions' in value)) return false;
  const { sessions } = value;
  return (
    Array.isArray(sessions) &&
    sessions.every(
      (one: unknown) =>
        typeof one === 'object' && one !== null && 'id' in one && typeof one.id === 'string',
    )
  );
}
