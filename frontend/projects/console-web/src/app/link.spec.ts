import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ATTEMPT_MS, Link, RETRY_MS } from './link';
import { last } from './testing';

describe('the link to the runner', () => {
  beforeEach(() => vi.useFakeTimers({ now: 1_000_000 }));
  afterEach(() => vi.useRealTimers());

  /** A link with one thing asked every five seconds, and when it was asked. */
  function polled() {
    const link = new Link();
    const asked: number[] = [];
    const stop = link.repeat(5000, () => asked.push(Date.now() - 1_000_000));
    return { link, asked, stop };
  }

  it('asks at once and then on its beat, while the runner answers', () => {
    const { asked, link } = polled();
    vi.advanceTimersByTime(10_000);
    expect(asked).toEqual([0, 5000, 10_000]);
    expect(link.again()).toBeUndefined();
  });

  it('stops the beat while the runner is silent, and says when it asks next', () => {
    const { asked, link } = polled();
    link.unanswered();
    expect(link.again()).toBe(1_000_000 + RETRY_MS[0]);
    vi.advanceTimersByTime(RETRY_MS[0] - 1);
    expect(asked).toEqual([0]);
    vi.advanceTimersByTime(1);
    expect(asked, 'asked at the time it said').toEqual([0, RETRY_MS[0]]);
  });

  it('waits longer after each attempt that fails, up to the longest wait', () => {
    const { link } = polled();
    const waits: number[] = [];
    for (let attempt = 0; attempt < RETRY_MS.length + 2; attempt++) {
      link.unanswered();
      const pause = (link.again() ?? 0) - Date.now();
      waits.push(pause);
      vi.advanceTimersByTime(pause);
    }
    expect(waits).toEqual([...RETRY_MS, last(RETRY_MS), last(RETRY_MS)]);
  });

  it('counts one attempt however many requests failed in it', () => {
    // Everything is asked together, so everything fails together: six failures
    // of one attempt must not climb six rungs.
    const { link } = polled();
    link.unanswered();
    link.unanswered();
    link.unanswered();
    expect(link.again()).toBe(1_000_000 + RETRY_MS[0]);
  });

  it('takes up the beat again on the first answer, from the shortest wait', () => {
    const { asked, link } = polled();
    let back = 0;
    link.recovered.subscribe(() => (back += 1));
    link.unanswered();
    vi.advanceTimersByTime(RETRY_MS[0]);
    link.unanswered();
    vi.advanceTimersByTime(RETRY_MS[1]);
    // The attempt just made is the one answered: nothing is asked twice.
    link.answered();
    expect(back).toBe(1);
    expect(link.again()).toBeUndefined();
    const before = asked.length;
    vi.advanceTimersByTime(5000);
    expect(asked.length).toBe(before + 1);
    vi.advanceTimersByTime(15_000);
    link.unanswered();
    expect(link.again()).toBe(Date.now() + RETRY_MS[0]);
  });

  it('keeps the wait growing when one thing stays unanswered while the rest answer', () => {
    // A message whose receipt is lost every time, beside a list that loads: each
    // attempt is answered and failed at once, and must not become one a second.
    const { link } = polled();
    const waits: number[] = [];
    RETRY_MS.forEach(() => {
      link.unanswered();
      const pause = (link.again() ?? 0) - Date.now();
      waits.push(pause);
      vi.advanceTimersByTime(pause);
      link.answered();
    });
    expect(waits).toEqual([...RETRY_MS]);
  });

  it('asks everything when an answer comes between attempts', () => {
    // Something pressed got through while the polls were waiting their turn.
    const { asked, link } = polled();
    vi.advanceTimersByTime(2000);
    link.unanswered();
    link.answered();
    expect(asked).toEqual([0, 2000]);
  });

  it('does not ask again on an answer to the attempt just made', () => {
    // One attempt, a failure and then an answer: asking everything again on
    // the answer would bring the same pair back, without end.
    const { asked, link } = polled();
    link.unanswered();
    vi.advanceTimersByTime(RETRY_MS[0]);
    const before = asked.length;
    for (let round = 0; round < 5; round++) {
      link.unanswered();
      link.answered();
    }
    expect(asked.length).toBe(before);
  });

  it('asks at once when the phone is back in the hand, without the wait', () => {
    const { asked, link } = polled();
    for (let attempt = 0; attempt < 4; attempt++) {
      link.unanswered();
      vi.advanceTimersByTime((link.again() ?? 0) - Date.now());
    }
    link.unanswered();
    const before = asked.length;
    link.now();
    expect(asked.length).toBe(before + 1);
    link.unanswered();
    expect(link.again(), 'the wait carried on from where it was').toBe(Date.now() + RETRY_MS[0]);
  });

  it('gives an attempt that hangs up as unanswered, and makes the next', () => {
    // No signal on a phone: the request neither fails nor is answered.
    const { asked, link } = polled();
    link.unanswered();
    vi.advanceTimersByTime(RETRY_MS[0]);
    expect(asked.length).toBe(2);
    vi.advanceTimersByTime(ATTEMPT_MS);
    expect(link.again(), 'still waiting on the attempt that hung').toBe(Date.now() + RETRY_MS[1]);
    vi.advanceTimersByTime(RETRY_MS[1]);
    expect(asked.length).toBe(3);
    // Answered in time, an attempt is not given up on afterwards.
    link.answered();
    vi.advanceTimersByTime(ATTEMPT_MS);
    expect(link.again()).toBeUndefined();
  });

  it('asks nothing for work that was stopped', () => {
    const { asked, link, stop } = polled();
    stop();
    vi.advanceTimersByTime(60_000);
    link.now();
    expect(asked).toEqual([0]);
  });
});
