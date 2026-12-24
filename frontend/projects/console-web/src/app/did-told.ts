import {
  DestroyRef,
  Injectable,
  type Signal,
  computed,
  effect,
  inject,
  signal,
} from '@angular/core';
import { Link } from '@xinutec/ui-scaffold';
import { type Observable, map } from 'rxjs';

import { ConsoleApi } from './console-api';
import { reason } from './errors';
import type { Done, Row, Timed, Told } from './models';
import { Roster } from './roster';
import { REREAD_MS } from './workflow';

/** What was last told, so that going into a row of it and back shows it at once. */
@Injectable({ providedIn: 'root' })
class LastTold {
  key = '';
  did?: Done;
}

/**
 * What was done for the message that begins at `at`, and read again while the
 * session is at work on it; with the calls behind one row, where one is asked for.
 * For a view's constructor: it stops with the view.
 */
export function toldOf(
  id: Signal<string>,
  at: Signal<number>,
  row?: Signal<Row>,
): {
  did: Signal<Done | undefined>;
  /** The calls behind the row; `undefined` until they are here. */
  events: Signal<readonly Timed[] | undefined>;
  trouble: Signal<string | undefined>;
} {
  const api = inject(ConsoleApi);
  const roster = inject(Roster);
  const link = inject(Link);
  const last = inject(LastTold);
  const told = signal<Told | undefined>(undefined);
  const trouble = signal<string | undefined>(undefined);
  const key = computed(() => `${id()}/${at()}`);
  const did = computed(() => told()?.did ?? (last.key === key() ? last.did : undefined));
  // Nothing more will be done for it: a message came after it, or the session rests.
  const over = computed(() => {
    const did = told()?.did;
    if (!did) return false;
    const session = roster.state()?.sessions.find((one) => one.id === id());
    return !did.latest || (session !== undefined && !session.working && did.running === 0);
  });
  inject(DestroyRef).onDestroy(roster.follow());
  effect((onCleanup) => {
    const [session, begins, asked] = [id(), at(), row?.()];
    const all = (): Observable<Told> =>
      api.didOne(session, begins).pipe(map((did) => ({ did, events: [] })));
    const read = () =>
      (asked ? api.didRow(session, begins, asked) : all()).subscribe({
        next: (got) => {
          Object.assign(last, { key: key(), did: got.did });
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
  return { did, events: computed(() => told()?.events), trouble };
}
