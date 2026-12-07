import { Injectable, Signal, signal } from '@angular/core';
import { Observable, Subject } from 'rxjs';

/**
 * How long to wait before each attempt in a row at a runner that does not answer,
 * the last one for every attempt after it. The first is under the wait before
 * silence is said at all, so a blip is over before anyone hears of it.
 */
export const RETRY_MS = [1000, 2000, 4000, 8000, 15_000] as const;
const LONGEST_MS = 15_000;

/** How long to wait before attempt number `failed`, counted from none. */
export function wait(failed: number): number {
  return RETRY_MS.at(failed) ?? LONGEST_MS;
}

/** Work repeated while the runner answers. */
interface Repeated {
  readonly every: number;
  readonly ask: () => void;
  timer?: ReturnType<typeof setInterval>;
}

/**
 * Whether the runner answers, and when it is next asked while it does not.
 *
 * One clock for everything that asks the runner on a timer: each poll keeping
 * its own meant a phone with no signal asked six things every few seconds for
 * ever, and no one of them could say when the next attempt was. Here every poll
 * stops while the runner is silent, all of them are tried together after a wait
 * that grows, and all resume on the first answer.
 *
 * It learns of answers and silence from every request — `host.ts` — so nothing
 * that polls has to report.
 */
@Injectable({ providedIn: 'root' })
export class Link {
  private readonly repeated = new Set<Repeated>();
  private readonly silent = signal<number | undefined>(undefined);
  private readonly back = new Subject<void>();
  private failed = 0;
  private waiting?: ReturnType<typeof setTimeout>;
  /** Whether everything has been asked since the runner last answered. */
  private tried = false;

  /** When the runner is next asked, in epoch milliseconds; nothing while it answers. */
  readonly again: Signal<number | undefined> = this.silent.asReadonly();

  /** Each time the runner answers after a silence. */
  readonly recovered: Observable<void> = this.back.asObservable();

  constructor() {
    if (typeof document === 'undefined') return;
    // Android freezes a cached app — timers stop — and the page that comes back
    // is whatever arrived before the phone went in a pocket. `visibilitychange`
    // rather than `focus`: a WebView loses visibility when its activity stops,
    // and a keyboard taking focus is not that.
    document.addEventListener('visibilitychange', () => {
      if (document.visibilityState === 'visible') this.now();
    });
    window.addEventListener('online', () => this.now());
  }

  /**
   * Do `ask` now and then every `every` milliseconds while the runner answers,
   * until the returned function is called.
   */
  repeat(every: number, ask: () => void): () => void {
    const one: Repeated = { every, ask };
    this.repeated.add(one);
    if (this.silent() === undefined) one.timer = setInterval(ask, every);
    ask();
    return () => {
      clearInterval(one.timer);
      this.repeated.delete(one);
    };
  }

  /** Ask everything now: the phone is back in the hand, or back on a network. */
  now(): void {
    if (this.silent() !== undefined) {
      // A fresh look, not the next rung of a wait that began in a pocket.
      clearTimeout(this.waiting);
      this.waiting = undefined;
      this.failed = 0;
      this.silent.set(Date.now());
    }
    this.attempt();
  }

  /** The runner said something, an error included. */
  answered(): void {
    if (this.silent() === undefined) return;
    clearTimeout(this.waiting);
    this.waiting = undefined;
    this.failed = 0;
    this.silent.set(undefined);
    for (const one of this.repeated) one.timer = setInterval(one.ask, one.every);
    // An answer to something pressed between attempts: the rest have not asked.
    if (!this.tried) this.attempt();
    this.tried = false;
    this.back.next();
  }

  /** A request got no answer at all. */
  unanswered(): void {
    // One wait per attempt, however many requests failed in it.
    if (this.waiting !== undefined) return;
    if (this.silent() === undefined) {
      for (const one of this.repeated) {
        clearInterval(one.timer);
        one.timer = undefined;
      }
    }
    const pause = wait(this.failed);
    this.failed += 1;
    this.tried = false;
    this.silent.set(Date.now() + pause);
    this.waiting = setTimeout(() => {
      this.waiting = undefined;
      this.attempt();
    }, pause);
  }

  private attempt(): void {
    this.tried = true;
    for (const one of [...this.repeated]) one.ask();
  }
}
