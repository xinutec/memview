import { Observable } from 'rxjs';

import { type Link, wait } from '@xinutec/ui-scaffold';
import type { Timed } from './models';

/** What the event stream yields: a message, or a change in the connection. */
export type Streamed =
  | { kind: 'event'; event: Timed; seq: number }
  | { kind: 'reset' }
  | { kind: 'caught-up' }
  /** Dropped; `again` is when the next attempt is made, in epoch milliseconds. */
  | { kind: 'offline'; again: number };

/** The part of `EventSource` this reads, so a test can stand in for it. */
export interface Source {
  onerror: ((event: Event) => void) | null;
  onmessage: ((message: MessageEvent<unknown>) => void) | null;
  addEventListener(type: string, heard: () => void): void;
  close(): void;
}

/**
 * A session's events from `after`, then live, for as long as anyone listens.
 *
 * The reconnecting is done here and not left to `EventSource`: the browser does
 * not say when it will try again, and after an answer that is an error it never
 * does. Each attempt asks from the last event that arrived, after the wait the
 * runner's own silence is given — [[Link]] — and at once when the runner answers
 * again: a stream can be down alone, so it counts its own failures. And up
 * alone, on a connection made before requests stopped being answered — so an
 * event arriving says nothing to [[Link]] about the runner.
 */
export function following(
  url: string,
  after: number,
  parse: (data: unknown) => Timed | undefined,
  link: Pick<Link, 'recovered'>,
  open: (url: string) => Source = (at) => new EventSource(at),
): Observable<Streamed> {
  return new Observable<Streamed>((to) => {
    let seen = after;
    let failed = 0;
    let source: Source | undefined;
    let waiting: ReturnType<typeof setTimeout> | undefined;
    const connect = (): void => {
      const opened = open(seen > 0 ? `${url}?after=${seen}` : url);
      source = opened;
      // The runner starts the transcript over: nothing held counts any more.
      opened.addEventListener('reset', () => {
        seen = 0;
        to.next({ kind: 'reset' });
      });
      opened.addEventListener('caught-up', () => {
        failed = 0;
        to.next({ kind: 'caught-up' });
      });
      opened.onmessage = (message) => {
        failed = 0;
        const seq = Number.parseInt(message.lastEventId, 10) || 0;
        if (seq > 0) seen = seq;
        const event = parse(message.data);
        if (event) to.next({ kind: 'event', event, seq });
      };
      opened.onerror = () => {
        // Closed, or the browser would retry beside this.
        opened.close();
        const pause = wait(failed);
        failed += 1;
        to.next({ kind: 'offline', again: Date.now() + pause });
        waiting = setTimeout(() => {
          waiting = undefined;
          connect();
        }, pause);
      };
    };
    connect();
    // The runner is back: no reason to sit out the rest of the wait.
    const back = link.recovered.subscribe(() => {
      if (waiting === undefined) return;
      clearTimeout(waiting);
      waiting = undefined;
      connect();
    });
    return () => {
      back.unsubscribe();
      clearTimeout(waiting);
      source?.close();
    };
  });
}
