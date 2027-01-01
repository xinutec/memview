import { describe, expect, it } from 'vitest';

import { CHAR, LINE, type Placed, draw } from './map-layout';
import { SubjectDot, Tie } from './models';

/** As many subjects as the real corpus has, of its sizes, under names of its lengths. */
const SIZES = [
  80, 69, 65, 37, 35, 31, 30, 28, 28, 26, 24, 24, 23, 21, 21, 20, 20, 20, 20, 19, 18, 16, 16, 15,
  15, 14, 13, 12, 10, 10, 9, 9, 8, 5, 5, 4, 2, 1, 1,
];
const KINDS = ['project', 'work', 'tools', 'project', 'you'];
const SUBJECTS: SubjectDot[] = SIZES.map((memories, i) => ({
  name: 'abcdefghij'.slice(0, 3 + (i % 7)) + String(i),
  kind: KINDS[i % KINDS.length] ?? '',
  about: '',
  memories,
}));
/** Each tied to one a few places before it, as each has one closest. */
const TIES: Tie[] = SUBJECTS.slice(3).map((s, i) => ({
  a: SUBJECTS[i]?.name ?? '',
  b: s.name,
  links: 5,
  closest: true,
}));

/** A phone, a column beside others, a tablet, a laptop. */
const WIDTHS = [380, 293, 390, 788, 980];

const at = (width: number): Placed[] => draw(SUBJECTS, TIES, width).subjects;

const apart = (a: Placed, b: Placed): number => Math.hypot(a.x - b.x, a.y - b.y) - a.r - b.r;

const pairs = (all: Placed[]): [Placed, Placed][] =>
  all.flatMap((a, i) => all.slice(i + 1).map((b): [Placed, Placed] => [a, b]));

describe('draw', () => {
  it.each(WIDTHS)('keeps circles apart and everything inside, %i wide', (width) => {
    const { height, subjects: placed } = draw(SUBJECTS, TIES, width);
    expect(placed.length).toBe(SUBJECTS.length);
    for (const [a, b] of pairs(placed)) {
      expect(apart(a, b), `${a.name} and ${b.name}`).toBeGreaterThan(0);
    }
    for (const s of placed) {
      const half = Math.max(s.r, (s.name.length * CHAR) / 2);
      expect(s.x - half, s.name).toBeGreaterThanOrEqual(0);
      expect(s.x + half, s.name).toBeLessThanOrEqual(width);
      expect(s.y - s.r, s.name).toBeGreaterThanOrEqual(0);
      expect(s.y + s.r + (s.inside ? 0 : LINE), s.name).toBeLessThanOrEqual(height);
    }
  });

  it.each(WIDTHS)('writes no name over another, %i wide', (width) => {
    const line = (s: Placed): number => (s.inside ? s.y : s.y + s.r + LINE / 2);
    for (const [a, b] of pairs(at(width))) {
      const beside = Math.abs(a.x - b.x) - ((a.name.length + b.name.length) * CHAR) / 2;
      const above = Math.abs(line(a) - line(b)) - LINE * 0.8;
      expect(Math.max(beside, above), `${a.name} and ${b.name}`).toBeGreaterThan(0);
    }
  });

  it('draws the same picture twice, so that a place can be learned', () => {
    expect(at(380)).toEqual(at(380));
  });

  it('puts a subject nearer to what it is closest to than to the rest', () => {
    const placed = at(788);
    const by = new Map(placed.map((s) => [s.name, s]));
    const mean = (gaps: number[]): number => gaps.reduce((sum, gap) => sum + gap, 0) / gaps.length;
    const tied = TIES.flatMap((tie) => {
      const [a, b] = [by.get(tie.a), by.get(tie.b)];
      return a && b ? [apart(a, b)] : [];
    });
    expect(mean(tied)).toBeLessThan(0.6 * mean(pairs(placed).map(([a, b]) => apart(a, b))));
  });

  it('shows how much is known by the size of the circle', () => {
    const placed = at(788);
    const [most, , , fourth] = placed;
    // Areas, not radii: twice as wide would read as four times as much.
    expect(((most?.r ?? 0) / (fourth?.r ?? 1)) ** 2).toBeCloseTo(80 / 37, 5);
  });
});
