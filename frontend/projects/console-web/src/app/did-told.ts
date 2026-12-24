import {
  DestroyRef,
  Injectable,
  type Signal,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from '@angular/core';
import { Link } from '@xinutec/ui-scaffold';

import { ConsoleApi } from './console-api';
import { reason } from './errors';
import type { Told } from './models';
import { Roster } from './roster';
import { REREAD_MS } from './workflow';

/** What was last told, so that going into a part of it and back shows it at once. */
@Injectable({ providedIn: 'root' })
class LastTold {
  key = '';
  told?: Told;
}

/**
 * What was done for the message that begins at `at`, and read again while the
 * session is at work on it. For a view's constructor: it stops with the view.
 */
export function toldOf(
  id: Signal<string>,
  at: Signal<number>,
): { told: Signal<Told | undefined>; trouble: Signal<string | undefined> } {
  const api = inject(ConsoleApi);
  const roster = inject(Roster);
  const link = inject(Link);
  const last = inject(LastTold);
  const told = signal<Told | undefined>(undefined);
  const trouble = signal<string | undefined>(undefined);
  // Nothing more will be done for it: a message came after it, or the session rests.
  const over = computed(() => {
    const did = told()?.did;
    if (!did) return false;
    const session = roster.state()?.sessions.find((one) => one.id === id());
    return !did.latest || (session !== undefined && !session.working && did.running === 0);
  });
  inject(DestroyRef).onDestroy(roster.follow());
  effect((onCleanup) => {
    const [session, begins] = [id(), at()];
    const key = `${session}/${begins}`;
    if (last.key === key) untracked(() => told.update((held) => held ?? last.told));
    const read = () =>
      api.didOne(session, begins).subscribe({
        next: (got) => {
          Object.assign(last, { key, told: got });
          told.set(got);
          trouble.set(undefined);
        },
        error: (wrong: unknown) => trouble.set(reason(wrong)),
      });
    if (over()) {
      read();
      return;
    }
    onCleanup(link.repeat(REREAD_MS, read));
  });
  return { told, trouble };
}
