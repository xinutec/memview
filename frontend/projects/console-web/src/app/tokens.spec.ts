import { describe, expect, it } from 'vitest';

import { filled, fullness, tokens } from './tokens';

describe('tokens', () => {
  it('rounds to thousands, which is the precision a glance wants', () => {
    expect(tokens(496_231)).toBe('496k');
  });

  it('leaves a round million round', () => {
    // `1.0M` reads as a measurement to one decimal place; the window is exactly
    // a million and saying so is the point.
    expect(tokens(1_000_000)).toBe('1M');
  });

  it('gives a part million one decimal', () => {
    expect(tokens(1_640_000)).toBe('1.6M');
  });
});

describe('fullness', () => {
  it('reads as a fraction when the window is known', () => {
    expect(fullness(496_231, 1_000_000)).toBe('496k / 1M');
  });

  it('gives the count alone when it is not', () => {
    // A conversation that is not running, and a resumed one that has not
    // finished a turn: both know how full they are and not what they are full
    // of, because the window is declared on the CLI's result line and never in
    // the transcript. The count is still the number people watch for.
    expect(fullness(340_000)).toBe('340k');
  });

  it('says nothing when nothing has been reported', () => {
    // Not `0k`, which on screen is a claim about an empty context where this is
    // the absence of a measurement.
    expect(fullness(undefined, 1_000_000)).toBeUndefined();
    expect(fullness(0)).toBeUndefined();
  });
});

describe('filled', () => {
  it('is the percent in use, quiet until compaction comes close', () => {
    expect(filled(340_000, 1_000_000)).toEqual({ fill: 34, warm: 0, hot: 0 });
    // Towards amber from 80 to 90, squared so it stays quiet early…
    expect(filled(850_000, 1_000_000)).toEqual({ fill: 85, warm: 0.25, hot: 0 });
    // …then towards red from 90 to 95, where a compaction runs out of room.
    expect(filled(925_000, 1_000_000)).toMatchObject({ fill: 93, warm: 1 });
    expect(filled(925_000, 1_000_000).hot).toBeCloseTo(0.6);
    expect(filled(990_000, 1_000_000)).toEqual({ fill: 99, warm: 1, hot: 1 });
  });

  it('says nothing where either half is unknown', () => {
    // A bar against no window would be a share of nothing.
    expect(filled(340_000, undefined)).toEqual({});
    expect(filled(undefined, 1_000_000)).toEqual({});
  });
});
