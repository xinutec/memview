import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { type Source, type Streamed, following } from './following-stream';
import { Link, RETRY_MS } from '@xinutec/ui-scaffold';
import type { Timed } from './models';
import { last } from './testing';

/** A connection as the browser gives it, driven by hand. */
class Fake implements Source {
  onerror: ((event: Event) => void) | null = null;
  onmessage: ((message: MessageEvent<unknown>) => void) | null = null;
  closed = false;
  private readonly named = new Map<string, () => void>();

  constructor(readonly url: string) {}

  addEventListener(type: string, heard: () => void): void {
    this.named.set(type, heard);
  }

  close(): void {
    this.closed = true;
  }

  says(seq: number): void {
    this.onmessage?.(new MessageEvent('message', { data: 'x', lastEventId: String(seq) }));
  }

  names(type: string): void {
    this.named.get(type)?.();
  }

  drops(): void {
    this.onerror?.(new Event('error'));
  }
}

const EVENT: Timed = { at: 1, kind: 'text', text: 'said' };

describe('following a session', () => {
  beforeEach(() => vi.useFakeTimers({ now: 1_000_000 }));
  afterEach(() => vi.useRealTimers());

  /** A stream being listened to: each connection made, and everything yielded. */
  function listening(after = 0) {
    const made: Fake[] = [];
    const got: Streamed[] = [];
    const link = new Link();
    const watching = following(
      '/api/sessions/s1/events',
      after,
      () => EVENT,
      link,
      (url) => {
        const fake = new Fake(url);
        made.push(fake);
        return fake;
      },
    ).subscribe((one) => got.push(one));
    return { made, got, watching, link };
  }

  it('asks again by itself after a drop, and says when', () => {
    const { made, got } = listening();
    last(made).drops();
    expect(got).toEqual([{ kind: 'offline', again: 1_000_000 + RETRY_MS[0] }]);
    expect(last(made).closed, 'left open, the browser retries beside this').toBe(true);
    vi.advanceTimersByTime(RETRY_MS[0] - 1);
    expect(made.length).toBe(1);
    vi.advanceTimersByTime(1);
    expect(made.length).toBe(2);
  });

  it('asks from the last event that arrived', () => {
    const { made } = listening(4);
    expect(last(made).url).toBe('/api/sessions/s1/events?after=4');
    last(made).says(5);
    last(made).says(6);
    last(made).drops();
    vi.advanceTimersByTime(RETRY_MS[0]);
    expect(last(made).url).toBe('/api/sessions/s1/events?after=6');
  });

  it('asks for everything once the runner starts the transcript over', () => {
    const { made } = listening(4);
    last(made).names('reset');
    last(made).drops();
    vi.advanceTimersByTime(RETRY_MS[0]);
    expect(last(made).url).toBe('/api/sessions/s1/events');
  });

  it('waits longer each time it fails in a row, up to the longest wait', () => {
    const { made, got } = listening();
    const waits: number[] = [];
    for (let attempt = 0; attempt < RETRY_MS.length + 2; attempt++) {
      const before = Date.now();
      last(made).drops();
      const said = last(got);
      const wait = said.kind === 'offline' ? said.again - before : -1;
      waits.push(wait);
      vi.advanceTimersByTime(wait);
    }
    expect(waits).toEqual([...RETRY_MS, last(RETRY_MS), last(RETRY_MS)]);
  });

  it('starts from the shortest wait again once the stream has worked', () => {
    const { made, got } = listening();
    last(made).drops();
    vi.advanceTimersByTime(RETRY_MS[0]);
    last(made).drops();
    vi.advanceTimersByTime(RETRY_MS[1]);
    last(made).names('caught-up');
    const before = Date.now();
    last(made).drops();
    expect(last(got)).toEqual({ kind: 'offline', again: before + RETRY_MS[0] });
  });

  it('asks at once when the runner answers again, not when its own wait is up', () => {
    const { made, link } = listening();
    last(made).drops();
    vi.advanceTimersByTime(RETRY_MS[0]);
    last(made).drops();
    link.unanswered();
    link.answered();
    expect(made.length).toBe(3);
    // And the wait it was sitting out is over with: no second connection.
    vi.advanceTimersByTime(60_000);
    expect(made.length).toBe(3);
  });

  it('stops asking when nobody listens', () => {
    const { made, watching } = listening();
    last(made).drops();
    watching.unsubscribe();
    vi.advanceTimersByTime(60_000);
    expect(made.length).toBe(1);
  });
});
