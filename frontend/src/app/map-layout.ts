import {
  forceCollide,
  forceLink,
  forceSimulation,
  forceX,
  forceY,
  type SimulationNodeDatum,
} from 'd3-force';

import { SubjectDot, Tie } from './models';

/** A subject where the map draws it, in pixels of the space it was given. */
export interface Placed extends SubjectDot {
  x: number;
  y: number;
  r: number;
  /** Whether its name is written on the circle; below it otherwise. */
  inside: boolean;
}

/** The map at one width: as tall as its subjects need. */
export interface Picture {
  height: number;
  subjects: Placed[];
}

/** Width of one character of a name on the map, and height of a line, in pixels. */
export const CHAR = 6.8;
export const LINE = 15;
/** What a subject's circle covers on average, in square pixels: on a small screen. */
const INK = 1840;
/** And where there is space: this part of it, all circles together. */
const FILL = 0.4;
/** The smallest circle that is still a mark. */
const SMALLEST = 7;
/** How far a name may run over its circle, both ends together: it reads on either. */
const OVER = 16;
/** Between two neighbours, so that none touches. */
const GAP = 5;
/** Half the smallest distance between two centres: a finger has to hit one. */
const REACH = 22;
/** How tightly circles of many sizes can be packed and still be moved about. */
const PACKED = 0.7;

/** Where each kind of knowledge gathers, as parts of the space from its middle. */
const PLACES: Readonly<Record<string, readonly [number, number]>> = {
  project: [-0.2, 0.06],
  work: [0.22, -0.2],
  tools: [0.22, 0.24],
  you: [-0.28, -0.34],
};

/**
 * Draw every subject in a space of this width: near what it is closest to, among
 * its own kind, on nobody's toes. The same picture each time for the same
 * subjects, so that a place can be learned.
 */
export function draw(
  subjects: readonly SubjectDot[],
  ties: readonly Tie[],
  width: number,
): Picture {
  const total = subjects.reduce((sum, s) => sum + s.memories, 0);
  const flat = Math.min(width * 0.62, 600);
  const ink = Math.max(subjects.length * INK, FILL * width * flat);
  const nodes = subjects.map((s): Placed & SimulationNodeDatum => {
    const r = Math.max(SMALLEST, Math.sqrt((ink / Math.PI) * (s.memories / total)));
    return { ...s, r, inside: s.name.length * CHAR < 2 * r + OVER, x: 0, y: 0 };
  });
  const half = (n: Placed): number => (n.name.length * CHAR) / 2;
  // The circle that holds a subject's own and its name, a name below it to its corners.
  const room = (n: Placed): number =>
    Math.max(REACH, n.inside ? Math.max(n.r, half(n)) : Math.hypot(half(n), n.r + LINE)) + GAP;
  const needed = nodes.reduce((sum, n) => sum + Math.PI * room(n) ** 2, 0);
  const height = Math.max(flat, needed / PACKED / width);

  const home = (kind: string): { x: number; y: number } => {
    const [x, y] = PLACES[kind] ?? [0, 0];
    return { x: width * (0.5 + x), y: height * (0.5 + y) };
  };
  nodes.forEach((n, i) => {
    // Around its kind's place in a spiral: the forces need a start, not a random one.
    n.x = home(n.kind).x + 40 * Math.cos(i * 2.4);
    n.y = home(n.kind).y + 40 * Math.sin(i * 2.4);
  });
  const at = new Map(nodes.map((n) => [n.name, n]));
  const pulls = ties.flatMap((tie) => {
    const [source, target] = [at.get(tie.a), at.get(tie.b)];
    return tie.closest && source && target
      ? [{ source, target, length: room(source) + room(target) }]
      : [];
  });
  const hold = (): void => {
    for (const n of nodes) {
      const side = Math.max(n.r, half(n)) + 2;
      n.x = Math.min(width - side, Math.max(side, n.x));
      n.y = Math.min(height - n.r - (n.inside ? 2 : LINE + 3), Math.max(n.r + 2, n.y));
    }
  };
  forceSimulation(nodes)
    .stop()
    .force('x', forceX<Placed>((n) => home(n.kind).x).strength(0.05))
    .force('y', forceY<Placed>((n) => home(n.kind).y).strength(0.05))
    .force(
      'tie',
      forceLink(pulls)
        .distance((pull) => pull.length)
        .strength(0.5),
    )
    .force('room', forceCollide<Placed>(room).iterations(3))
    .force('edge', hold)
    .tick(300);
  // The last step moved them once more.
  hold();
  // What the circles left free above and below is not the map's.
  const top = Math.min(...nodes.map((n) => n.y - n.r)) - 2;
  const foot = Math.max(...nodes.map((n) => n.y + n.r + (n.inside ? 2 : LINE + 3)));
  for (const n of nodes) n.y -= top;
  return { height: Math.max(0, foot - top), subjects: nodes };
}
