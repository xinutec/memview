/**
 * 3D force-directed layout, perspective projection and neighbourhood search for
 * the memory link graph.
 *
 * Deliberately dependency-free and separate from the component: at corpus scale
 * (~320 nodes, ~700 edges) a hand-rolled O(n²) solver is a few hundred lines
 * cheaper than a WebGL graph library and renders in plain canvas 2D, where text
 * labels are trivial. Keeping the maths here also makes it testable — a canvas
 * proves nothing under vitest, which has neither layout nor pixels.
 *
 * Everything is deterministic: the same corpus lays out identically twice, so a
 * bug report or a screenshot is reproducible. `Math.random` would forfeit that.
 */

export interface Vec3 {
  x: number;
  y: number;
  z: number;
}

export interface LayoutNode {
  name: string;
  pos: Vec3;
  vel: Vec3;
  /** This node's group anchor; null = ungrouped, anchored at the origin. */
  anchor: Vec3 | null;
}

export interface Layout {
  nodes: LayoutNode[];
  /** name → index into `nodes`. */
  index: Map<string, number>;
  /** Edges as index pairs — resolved once, so the hot loop never hashes. */
  pairs: [number, number][];
  /** How hard each pair's spring pulls, as a share of the full spring. */
  stiffness: number[];
  /** Affinities as index pairs with their strength. */
  soft: [number, number, number][];
  /** Simulation temperature: 1 at rest-start, cooling to 0. */
  alpha: number;
}

/** What the layout needs to know about a memory: who it is, and where it belongs. */
export interface LayoutInput {
  name: string;
  /**
   * The group whose territory this memory sits in, or null for one that belongs
   * to none.
   *
   * Deliberately not called a section. The grouping that organises the picture
   * is the one found in the links ({@link clusterLevels}), not the one read off
   * MEMORY.md — and on the live corpus those two disagree about half the time
   * at map scale. The layout has no business knowing which it was handed.
   */
  group: string | null;
}

/**
 * A pull between two memories that the corpus never wrote down.
 *
 * Mined from the session transcripts: how often the two turn up in the same
 * piece of work. Kept as a distinct kind of edge rather than merged into
 * {@link Edge}, because they answer different questions and the layout has to
 * be able to weigh them differently — a link is a claim somebody made, an
 * affinity is a habit nobody noticed.
 */
export interface Affinity {
  readonly a: string;
  readonly b: string;
  /**
   * Normalised pointwise mutual information, **-1..1**. Scales the pull.
   *
   * **The mine keeps only npmi > 0** (memview#1307). It used to admit pairs by
   * session support alone, and with a couple of dozen sessions two popular
   * memories sharing the minimum three really are below chance — so 78% of the
   * artefact arrived negative, was clamped to zero here, and was still counted
   * as an affinity and listed as a companion. A below-chance pair is not a
   * habit; it is dropped where every consumer agrees, at the mine. The clamp
   * below stays, against a stale or degenerate artefact.
   */
  readonly npmi: number;
  /** Distinct sessions both were used in — the support behind the npmi. */
  readonly sessions?: number;
}

export interface Edge {
  source: string;
  target: string;
  /** What the link claims, or null/absent for a plain mention. */
  relation?: string | null;
}

export interface Camera {
  /** Rotation about the vertical axis, radians. */
  yaw: number;
  /** Rotation about the horizontal axis, radians. */
  pitch: number;
  /**
   * Eye distance from the origin, in world units. This sets how strongly
   * perspective bites (how much nearer things loom) — it is NOT the zoom.
   * Deriving scale from distance alone gives `distance / depth`, which is
   * exactly 1 at the origin plane whatever the distance: the picture then
   * renders one world unit per pixel forever, no fit is possible, and a graph
   * wider than the canvas is permanently clipped.
   */
  distance: number;
  /** Pixels per world unit at the origin plane — the actual zoom. */
  zoom: number;
  /**
   * The world point that lands at the centre of the canvas.
   *
   * Required, not optional. Walking the graph means the camera has to be able
   * to look at somewhere other than the middle of the corpus, and a field that
   * defaults to the origin when forgotten produces a picture that is subtly
   * wrong rather than one that fails to compile.
   */
  target: Vec3;
}

export interface Projected {
  x: number;
  y: number;
  /** Distance from the eye — painter's-algorithm sort key and fog input. */
  depth: number;
  /** Perspective scale factor at this depth (1 = at the origin plane). */
  scale: number;
}

const REPULSION = 2400;
const SPRING = 0.045;
const REST_LENGTH = 26;
const DAMPING = 0.82;
const CENTERING = 0.004;
const COOLING = 0.985;
/**
 * Pull toward the node's group anchor. This is what stops the picture reading as
 * a random scatter: without it the ONLY forces are links, and a grouping whose
 * members cite outside it as often as within smears uniformly into one ball.
 * Kept well below SPRING so links still visibly drag a memory toward what it
 * cites — a group claims territory, it doesn't imprison.
 */
const GROUP_PULL = 0.022;
/**
 * Strength of the pull between two memories used together, at full confidence.
 *
 * Just under SPRING, and both facts matter. Under, because a written link is a
 * claim somebody made on purpose while an affinity is a correlation over
 * thirteen sessions, about a third of which are coincidence — so a stated link
 * must always outweigh a habit of the same nominal strength. Only just under,
 * because the first value tried here (0.012) moved co-used memories to 0.94x
 * where they sat without it: wired, computing, and doing nothing anyone could
 * see. Measured, not guessed — `scripts/graph-report.mjs` lays the same corpus
 * out twice, with and without, and fails the build if this goes inert again.
 */
const AFFINITY_SPRING = 0.04;
/**
 * Rest length for an affinity, longer than a link's.
 *
 * Two memories used together are not necessarily *about* each other, so they
 * should end up neighbours rather than sitting on top of one another. Pulling
 * them to the same distance as a stated link would claim more than the evidence
 * supports.
 *
 * The spring is one-sided: it pulls a far pair in and does NOTHING to a
 * near one. Co-use is evidence two memories belong near each other; it is no
 * evidence they must sit exactly this far apart. A two-sided spring at this
 * rest fought the links — 51.5% of the pulling pairs are also linked
 * (memview#1307), a link holds its pair at REST_LENGTH 26, inside this rest,
 * and `strength * (d - 40)` there is negative: the "affinity" pushed the most
 * co-used pairs APART, which is why the force measured inert (0.95x) while
 * every part of it looked right.
 */
const AFFINITY_REST = 40;
const ORIGIN: Vec3 = { x: 0, y: 0, z: 0 };

/**
 * An element of a dense array, by an index the caller's own structure produced.
 *
 * The clustering arrays below are built `length: size` and indexed by node id,
 * so an absent element is a bug in the graph rather than a case to handle.
 * `noUncheckedIndexedAccess` cannot see that, and a `?? 0` in its place would
 * turn the bug into a layout that is silently wrong instead of one that stops.
 */
function nth<T>(dense: readonly T[], i: number): T {
  const value = dense[i];
  if (value === undefined) throw new Error(`graph: no entry ${i} of ${dense.length}`);
  return value;
}
/** Below this the picture has stopped visibly moving, so the loop can idle. */
export const SETTLED = 0.02;
/** Guards the inverse-square term when two nodes land almost on top of another. */
const MIN_DISTANCE = 0.5;

/**
 * Deterministic, well-spread starting positions: the Fibonacci sphere, whose
 * golden-angle spiral avoids the clumping at the poles that naive spherical
 * coordinates produce. A good starting spread matters — force layouts fall into
 * local minima, and a clumped start reliably finds a bad one.
 */
function seedPosition(i: number, total: number, radius: number): Vec3 {
  const t = total > 1 ? i / (total - 1) : 0.5;
  const y = 1 - 2 * t;
  const ring = Math.sqrt(Math.max(0, 1 - y * y));
  const theta = Math.PI * (3 - Math.sqrt(5)) * i;
  return {
    x: Math.cos(theta) * ring * radius,
    y: y * radius,
    z: Math.sin(theta) * ring * radius,
  };
}

/**
 * Give every group a home on a sphere, in the order it was handed over.
 *
 * Adjacent groups land adjacent in space, so a caller that passes them in a
 * meaningful order gets that order back in the picture. A memory in no group
 * anchors at the origin — floating unattached in the middle is an honest
 * depiction of one nothing has claimed.
 */
function groupAnchors(groups: readonly string[], radius: number): Map<string, Vec3> {
  const anchors = new Map<string, Vec3>();
  groups.forEach((group, i) => {
    anchors.set(group, seedPosition(i, groups.length, radius));
  });
  return anchors;
}

/**
 * How the springs of a layout are weighed.
 *
 * `even` pulls every link alike, which suits hundreds of memories held apart
 * by their groups. On the overview's few regions it clumps (memview#1306): the
 * handful linked to nearly all the others draw the whole map onto themselves.
 * `by-exclusivity` makes a spring as strong as its less-linked end is
 * exclusive — a region with one link is held by it at full strength, two hubs
 * barely hold each other — which is d3-force's default link strength, for the
 * same reason. Measured on the live corpus as the view frames it, the mean
 * over a full turn of the camera: 21.5 of 29 names drawn becomes 23.5, and the
 * names reach 11 of 16 cells of the stage instead of 7. Run `graph-report`.
 */
export type Springs = 'even' | 'by-exclusivity';

export function createLayout(
  inputs: readonly LayoutInput[],
  edges: readonly Edge[],
  groups: readonly string[] = [],
  affinities: readonly Affinity[] = [],
  springs: Springs = 'even',
): Layout {
  const radius = 12 * Math.cbrt(Math.max(1, inputs.length));
  const anchors = groupAnchors(groups, radius * 0.62);
  const index = new Map<string, number>();
  inputs.forEach((input, i) => index.set(input.name, i));
  const nodes: LayoutNode[] = inputs.map((input, i) => {
    const anchor = input.group === null ? null : (anchors.get(input.group) ?? null);
    const seed = seedPosition(i, inputs.length, radius);
    // Start inside the group's territory rather than anywhere on the sphere: a
    // force layout settles into whatever local minimum it starts near, so
    // seeding by group is most of what makes the groups hold together.
    const pos =
      anchor === null
        ? { x: seed.x * 0.35, y: seed.y * 0.35, z: seed.z * 0.35 }
        : {
            x: anchor.x + seed.x * 0.3,
            y: anchor.y + seed.y * 0.3,
            z: anchor.z + seed.z * 0.3,
          };
    return { name: input.name, pos, vel: { x: 0, y: 0, z: 0 }, anchor };
  });
  const pairs: [number, number][] = [];
  for (const edge of edges) {
    const a = index.get(edge.source);
    const b = index.get(edge.target);
    // An edge naming a node we don't have is dropped rather than crashing the
    // layout: the API shouldn't emit one, and if it ever does, the view degrades
    // instead of going blank.
    if (a !== undefined && b !== undefined && a !== b) pairs.push([a, b]);
  }
  const soft: [number, number, number][] = [];
  for (const affinity of affinities) {
    const a = index.get(affinity.a);
    const b = index.get(affinity.b);
    // Clamped rather than trusted: npmi is bounded above by 1 but a degenerate
    // corpus can produce a value at the boundary, and a negative one would push
    // instead of pull — which is a claim this has no evidence for.
    if (a === undefined || b === undefined || a === b) continue;
    soft.push([a, b, Math.max(0, Math.min(1, affinity.npmi))]);
  }
  const degree = nodes.map(() => 0);
  for (const [a, b] of pairs) {
    degree[a] = nth(degree, a) + 1;
    degree[b] = nth(degree, b) + 1;
  }
  const stiffness = pairs.map(([a, b]) =>
    springs === 'even' ? 1 : 1 / Math.min(nth(degree, a), nth(degree, b)),
  );
  return { nodes, index, pairs, stiffness, soft, alpha: 1 };
}

/**
 * One simulation tick: all-pairs repulsion, spring attraction along edges, a
 * weak pull to the origin so disconnected components can't drift away forever.
 * Mutates in place and cools `alpha`.
 */
export function stepLayout(layout: Layout): void {
  const { nodes, pairs, soft } = layout;
  const n = nodes.length;
  for (const node of nodes) {
    node.vel.x *= DAMPING;
    node.vel.y *= DAMPING;
    node.vel.z *= DAMPING;
  }

  for (let i = 0; i < n; i++) {
    const a = nodes[i];
    if (!a) continue;
    for (let j = i + 1; j < n; j++) {
      const b = nodes[j];
      if (!b) continue;
      let dx = a.pos.x - b.pos.x;
      let dy = a.pos.y - b.pos.y;
      let dz = a.pos.z - b.pos.z;
      let d2 = dx * dx + dy * dy + dz * dz;
      if (d2 < MIN_DISTANCE) {
        // Coincident nodes have no direction to separate along; nudge them apart
        // along a fixed axis mix so the result stays deterministic.
        dx = (i % 3) - 1;
        dy = (j % 3) - 1;
        dz = ((i + j) % 3) - 1;
        d2 = Math.max(MIN_DISTANCE, dx * dx + dy * dy + dz * dz);
      }
      const d = Math.sqrt(d2);
      const force = REPULSION / d2 / d;
      a.vel.x += dx * force;
      a.vel.y += dy * force;
      a.vel.z += dz * force;
      b.vel.x -= dx * force;
      b.vel.y -= dy * force;
      b.vel.z -= dz * force;
    }
  }

  for (const [at, [i, j]] of pairs.entries()) {
    const a = nodes[i];
    const b = nodes[j];
    if (!a || !b) continue;
    const dx = b.pos.x - a.pos.x;
    const dy = b.pos.y - a.pos.y;
    const dz = b.pos.z - a.pos.z;
    const d = Math.sqrt(dx * dx + dy * dy + dz * dz) || MIN_DISTANCE;
    const force = SPRING * (layout.stiffness[at] ?? 1) * (d - REST_LENGTH);
    const ux = (dx / d) * force;
    const uy = (dy / d) * force;
    const uz = (dz / d) * force;
    a.vel.x += ux;
    a.vel.y += uy;
    a.vel.z += uz;
    b.vel.x -= ux;
    b.vel.y -= uy;
    b.vel.z -= uz;
  }

  // The same spring as a link, at a fraction of the strength and a longer rest.
  // Applied after the links so that where the two disagree, the stated
  // structure has already had its say.
  for (const [i, j, strength] of soft) {
    const a = nodes[i];
    const b = nodes[j];
    if (!a || !b) continue;
    const dx = b.pos.x - a.pos.x;
    const dy = b.pos.y - a.pos.y;
    const dz = b.pos.z - a.pos.z;
    const d = Math.sqrt(dx * dx + dy * dy + dz * dz) || MIN_DISTANCE;
    // One-sided: a pair already nearer than the rest is left exactly where its
    // links put it. See AFFINITY_REST for the measured failure a two-sided
    // spring caused here.
    const stretch = d - AFFINITY_REST;
    if (stretch <= 0) continue;
    const force = AFFINITY_SPRING * strength * stretch;
    const ux = (dx / d) * force;
    const uy = (dy / d) * force;
    const uz = (dz / d) * force;
    a.vel.x += ux;
    a.vel.y += uy;
    a.vel.z += uz;
    b.vel.x -= ux;
    b.vel.y -= uy;
    b.vel.z -= uz;
  }

  for (const node of nodes) {
    // An ungrouped node anchors at the origin, and at the SAME strength as a
    // grouped one. Leaving it to the much weaker CENTERING term instead let
    // repulsion win and flung it to the outer shell — the opposite of the
    // "floating unattached in the middle" this is meant to depict.
    const anchor = node.anchor ?? ORIGIN;
    node.vel.x += (anchor.x - node.pos.x) * GROUP_PULL;
    node.vel.y += (anchor.y - node.pos.y) * GROUP_PULL;
    node.vel.z += (anchor.z - node.pos.z) * GROUP_PULL;
    node.vel.x -= node.pos.x * CENTERING;
    node.vel.y -= node.pos.y * CENTERING;
    node.vel.z -= node.pos.z * CENTERING;
    node.pos.x += node.vel.x * layout.alpha;
    node.pos.y += node.vel.y * layout.alpha;
    node.pos.z += node.vel.z * layout.alpha;
  }

  layout.alpha *= COOLING;
}

/**
 * Distance from `centre` to the furthest node — what the camera must frame.
 *
 * `names` restricts the measurement to a subset, which is what makes framing a
 * neighbourhood possible: the whole corpus is ~330 units across, so a camera
 * that always measured every node could only ever show the whole ball.
 */
export function boundingRadius(
  layout: Layout,
  centre: Vec3 = ORIGIN,
  names?: ReadonlySet<string>,
): number {
  let max = 1;
  for (const node of layout.nodes) {
    if (names && !names.has(node.name)) continue;
    const d = Math.hypot(node.pos.x - centre.x, node.pos.y - centre.y, node.pos.z - centre.z);
    if (d > max) max = d;
  }
  return max;
}

/**
 * The smallest radius the camera will frame, in world units.
 *
 * Without a floor, focusing a memory that links to nothing gives a
 * neighbourhood of one node, a radius of zero, and a zoom of several hundred
 * pixels per world unit — the reader arrives at a single dot filling the canvas
 * with no context at all. This is roughly one spring rest length, so an
 * unlinked memory sits at the scale its neighbours would have occupied.
 */
export const MIN_FRAME_RADIUS = 34;

/** Where the camera should look, and how tightly, to show a set of memories. */
export interface Framing {
  readonly target: Vec3;
  readonly zoom: number;
}

/**
 * Frame `names` centred on `centre`.
 *
 * Centred on the focused memory itself rather than on the centroid of its
 * neighbourhood: the reader clicked one thing, and putting that thing dead in
 * the middle is what makes the step legible. A centroid drifts with whichever
 * side of the neighbourhood happens to be bigger, so the node you asked for
 * ends up off-centre by an amount that changes every step.
 *
 * With no centre this frames the whole corpus about the origin, which is the
 * unfocused view.
 */
/**
 * `view` picks WHICH fit. With the camera's angles the frame is the
 * projected bounding box ([`fitBox`]) and fills both dimensions; without them
 * only the angle-independent bounding sphere is available ([`fitZoom`]), which
 * wastes the narrower one. The sphere is not wrong, it is what can be computed
 * without knowing where the camera is standing — so it stays the default rather
 * than being replaced by a guessed set of angles.
 */
export function frameFor(
  layout: Layout,
  centre: string | null,
  names: ReadonlySet<string> | null,
  width: number,
  height: number,
  margin = 1.15,
  view?: Pick<Camera, 'yaw' | 'pitch' | 'distance'>,
): Framing {
  const i = centre === null ? undefined : layout.index.get(centre);
  const at = i === undefined ? ORIGIN : nth(layout.nodes, i).pos;
  // Copied, not aliased: node positions are mutated in place by every step, so
  // holding the reference would make the camera track a moving node silently
  // and skip the easing the caller is about to do.
  const target = { x: at.x, y: at.y, z: at.z };
  if (view !== undefined) {
    return { target, zoom: fitBox(layout, target, names, view, width, height, margin) };
  }
  const radius = Math.max(MIN_FRAME_RADIUS, boundingRadius(layout, target, names ?? undefined));
  return { target, zoom: fitZoom(radius, width, height, margin) };
}

/** World point → screen point. Yaw about Y, then pitch about X, then perspective. */
export function project(p: Vec3, cam: Camera, width: number, height: number): Projected {
  const cy = Math.cos(cam.yaw);
  const sy = Math.sin(cam.yaw);
  const cp = Math.cos(cam.pitch);
  const sp = Math.sin(cam.pitch);
  // Translate before rotating, so `target` is the point that lands dead centre
  // whatever the camera angle.
  const tx = p.x - cam.target.x;
  const ty = p.y - cam.target.y;
  const tz = p.z - cam.target.z;
  const x1 = tx * cy - tz * sy;
  const z1 = tx * sy + tz * cy;
  const y2 = ty * cp - z1 * sp;
  const z2 = ty * sp + z1 * cp;
  // Clamp so a node that swings behind the eye is pushed to the far plane rather
  // than projecting to a mirrored position in front of it.
  const depth = Math.max(1, z2 + cam.distance);
  const scale = (cam.zoom * cam.distance) / depth;
  return { x: width / 2 + x1 * scale, y: height / 2 + y2 * scale, depth, scale };
}

/**
 * How far to move the camera's target so the picture follows a screen drag of
 * `dx`, `dy` pixels.
 *
 * The inverse of {@link project}'s rotation, evaluated in the plane through the
 * target: undo the pitch, then the yaw, holding depth fixed. Holding depth is
 * what makes a pan a pan — solving without that constraint is under-determined,
 * since every point along the ray under the cursor projects to the same pixel,
 * and picking the wrong one slides the graph toward or away from the eye while
 * it moves sideways.
 *
 * Scale is the zoom alone, because at the target's own depth the perspective
 * factor is exactly 1 — that plane is where the reader is looking, so a drag
 * tracks the cursor there and only there. Nearer nodes drift slightly faster
 * than the finger and further ones slower, which is what parallax is.
 *
 * Returned as the vector to SUBTRACT from the target: dragging right moves the
 * camera left, which is what makes the content come with you.
 */
export function panDelta(dx: number, dy: number, cam: Camera): Vec3 {
  const scale = Math.max(cam.zoom, 1e-6);
  const x1 = dx / scale;
  const y2 = dy / scale;
  const cy = Math.cos(cam.yaw);
  const sy = Math.sin(cam.yaw);
  const cp = Math.cos(cam.pitch);
  const sp = Math.sin(cam.pitch);
  // Undo the pitch with z2 held at 0 — the target's own plane.
  const ty = y2 * cp;
  const z1 = -y2 * sp;
  // Undo the yaw.
  return { x: x1 * cy + z1 * sy, y: ty, z: -x1 * sy + z1 * cy };
}

/**
 * The zoom that frames a graph of `radius` world units inside `width`×`height`,
 * leaving `margin` proportional padding so nodes don't sit against the edge.
 */
export function fitZoom(radius: number, width: number, height: number, margin = 1.15): number {
  return Math.min(width, height) / 2 / Math.max(1, radius * margin);
}

/**
 * The zoom that frames the same nodes against the projected BOUNDING BOX rather
 * than a bounding sphere.
 *
 * A sphere fits the wider extent and wastes the narrower one
 * (memview#1306c). [`fitZoom`] divides `min(width, height)` by ONE radius, so a
 * blob that projects wider than it is tall — which this corpus does — fills the
 * binding dimension and leaves the other empty. Measured on the cold `/graph`
 * view at phone width: about a third of the canvas empty above and below.
 *
 * Exact rather than iterative, because the projection is LINEAR in zoom.
 * [`project`] computes `scale = zoom * distance / depth`, and `depth` does not
 * depend on zoom — so a node's offset from the centre is proportional to it.
 * Measuring each offset at `zoom: 1` gives the reach per unit of zoom, and the
 * fit is then a division.
 *
 * Measured THROUGH [`project`], not by repeating its arithmetic. A second
 * copy of the rotation would be a fit that drifts from what is drawn, and two
 * implementations of one idea disagreeing silently is the failure this module is
 * careful about everywhere else.
 */
export function fitBox(
  layout: Layout,
  target: Vec3,
  names: ReadonlySet<string> | null,
  view: Pick<Camera, 'yaw' | 'pitch' | 'distance'>,
  width: number,
  height: number,
  margin = 1.15,
): number {
  const probe: Camera = { ...view, target, zoom: 1 };
  let reachX = 0;
  let reachY = 0;
  for (const node of layout.nodes) {
    if (names !== null && !names.has(node.name)) continue;
    const at = project(node.pos, probe, width, height);
    reachX = Math.max(reachX, Math.abs(at.x - width / 2));
    reachY = Math.max(reachY, Math.abs(at.y - height / 2));
  }
  // Nothing framed, or every framed node on top of the target. A zero reach
  // divides to Infinity and would snap the camera inside a single dot, so this
  // hands back the sphere fit, which carries its own floor.
  if (reachX <= 0 && reachY <= 0) {
    return fitZoom(MIN_FRAME_RADIUS, width, height, margin);
  }
  const forWidth = reachX > 0 ? width / 2 / (reachX * margin) : Infinity;
  const forHeight = reachY > 0 ? height / 2 / (reachY * margin) : Infinity;
  return Math.min(forWidth, forHeight);
}

/**
 * Names within `depth` hops of `root`, following links in BOTH directions.
 *
 * Direction is deliberately ignored: "what is this connected to" doesn't depend
 * on which memory happened to write the link. This is what answers *which rules
 * govern this project* — the rules cite the projects about as often as the
 * reverse, so a directed walk would miss half of them.
 *
 * The returned set includes `root` itself (at hop 0). An unknown root yields an
 * empty set, not a set containing a name the graph doesn't have.
 */
export function neighbourhood(
  edges: readonly Edge[],
  names: readonly string[],
  root: string,
  depth: number,
): Set<string> {
  const found = new Set<string>();
  if (!names.includes(root)) return found;
  const adjacency = new Map<string, string[]>();
  const link = (a: string, b: string): void => {
    const list = adjacency.get(a);
    if (list) list.push(b);
    else adjacency.set(a, [b]);
  };
  for (const edge of edges) {
    link(edge.source, edge.target);
    link(edge.target, edge.source);
  }
  found.add(root);
  let frontier = [root];
  for (let hop = 0; hop < depth; hop++) {
    const next: string[] = [];
    for (const name of frontier) {
      for (const neighbour of adjacency.get(name) ?? []) {
        if (!found.has(neighbour)) {
          found.add(neighbour);
          next.push(neighbour);
        }
      }
    }
    if (next.length === 0) break;
    frontier = next;
  }
  return found;
}

/**
 * Which way the link between two memories was written.
 *
 * Kept, even though {@link neighbourhood} deliberately ignores direction when
 * deciding what is *connected*. Reading is not walking: "this memory cites that
 * one" and "that one cites this" are different claims about the corpus, and a
 * list that flattened them would hide which memory chose to make the link.
 */
export type LinkDirection = 'out' | 'in' | 'both';

export interface Neighbour {
  readonly name: string;
  readonly direction: LinkDirection;
  /**
   * What the link claims, or null for a plain mention.
   *
   * Reported beside the direction rather than folded into it: "this rule
   * governs that project" and "that project is governed by this rule" are the
   * same claim seen from two ends, and a walk needs both halves to describe
   * where it can go.
   */
  readonly relation: string | null;
}

/**
 * Every memory one hop from `root`, with the direction of the link.
 *
 * Sorted by name so the list a reader is walking does not reshuffle between
 * steps — a list whose order depends on edge order in the API response makes
 * the same neighbourhood look different on every visit.
 */
export function neighboursOf(edges: readonly Edge[], root: string): Neighbour[] {
  const seen = new Map<string, LinkDirection>();
  const claims = new Map<string, string>();
  const note = (name: string, direction: LinkDirection, relation?: string | null): void => {
    const had = seen.get(name);
    // Cited in one direction already and now the other: the two memories point
    // at each other, which is worth showing as such rather than as a duplicate.
    seen.set(name, had === undefined || had === direction ? direction : 'both');
    // A claim beats a plain mention. Two memories can link each other, one
    // saying something and one just pointing, and the one that says something
    // is the one worth reporting.
    if (relation) claims.set(name, relation);
  };
  for (const edge of edges) {
    if (edge.source === root && edge.target !== root) note(edge.target, 'out', edge.relation);
    if (edge.target === root && edge.source !== root) note(edge.source, 'in', edge.relation);
  }
  return [...seen]
    .map(([name, direction]) => ({ name, direction, relation: claims.get(name) ?? null }))
    .sort((a, b) => a.name.localeCompare(b.name));
}

/**
 * A memory the work keeps reaching for alongside another one.
 *
 * The counterpart of {@link Neighbour}: a neighbour is somewhere the corpus says
 * you can go, a companion is somewhere the work kept going anyway. Whether the
 * two agree is the interesting part, so {@link Companion.linked} is carried
 * rather than used to filter — a habit nobody wrote down is exactly the case
 * worth surfacing, and one that was written down is corroboration.
 */
export interface Companion {
  readonly name: string;
  /** Normalised mutual information — how much more than chance. */
  readonly npmi: number;
  /** Distinct sessions behind it; 0 when the miner did not report support. */
  readonly sessions: number;
  /** The corpus already links these two, in either direction. */
  readonly linked: boolean;
}

/**
 * Every memory used together with `root`, strongest first.
 *
 * Affinities are stored once per unordered pair, so both ends have to be
 * checked — reading only `a` would silently show the habit to one of the two
 * memories involved and hide it from the other.
 */
export function companionsOf(
  affinities: readonly Affinity[],
  edges: readonly Edge[],
  root: string,
): Companion[] {
  const linked = new Set<string>();
  for (const edge of edges) {
    if (edge.source === root) linked.add(edge.target);
    if (edge.target === root) linked.add(edge.source);
  }
  const found: Companion[] = [];
  for (const affinity of affinities) {
    const other = affinity.a === root ? affinity.b : affinity.b === root ? affinity.a : null;
    if (other === null || other === root) continue;
    found.push({
      name: other,
      npmi: affinity.npmi,
      sessions: affinity.sessions ?? 0,
      linked: linked.has(other),
    });
  }
  // Name breaks the tie, so equal-strength companions keep a stable order
  // across visits rather than following the artefact's row order.
  return found.sort((a, b) => b.npmi - a.npmi || a.name.localeCompare(b.name));
}

/**
 * A group of memories that link to each other more than to the rest of the
 * corpus — found from the links, not read off the index.
 */
export interface Cluster {
  /**
   * The most-connected member, which is what the cluster gets called.
   *
   * Named after a member rather than by summarising them, because a summary
   * would be a claim about what the cluster *means* and nothing here knows
   * that. "the dev-lint cluster" is checkable; "tooling and quality" is not.
   */
  readonly core: string;
  /** Members, most-connected first. */
  readonly members: readonly string[];
}

/** A weighted graph — needed because Louvain's aggregation produces weights. */
interface Weighted {
  /** Per node: neighbour index → edge weight. */
  readonly adj: Map<number, number>[];
  /** Weight of each node's self-loop (edges collapsed by aggregation). */
  readonly self: number[];
  /** Weighted degree, counting a self-loop twice. */
  readonly degree: number[];
  /** Sum of all degrees — twice the total edge weight. */
  readonly volume: number;
}

function weightedFrom(size: number, links: readonly [number, number, number][]): Weighted {
  const adj = Array.from({ length: size }, () => new Map<number, number>());
  const self = new Array<number>(size).fill(0);
  const degree = new Array<number>(size).fill(0);
  let volume = 0;
  for (const [a, b, w] of links) {
    if (a === b) {
      self[a] = nth(self, a) + w;
      degree[a] = nth(degree, a) + 2 * w;
      volume += 2 * w;
      continue;
    }
    nth(adj, a).set(b, (nth(adj, a).get(b) ?? 0) + w);
    nth(adj, b).set(a, (nth(adj, b).get(a) ?? 0) + w);
    degree[a] = nth(degree, a) + w;
    degree[b] = nth(degree, b) + w;
    volume += 2 * w;
  }
  return { adj, self, degree, volume };
}

/**
 * One Louvain level: move each node to whichever neighbouring community gains
 * the most modularity, repeating until nothing moves.
 *
 * Deterministic — nodes are visited in index order and ties keep the incumbent.
 * The usual formulation shuffles, which would make the same corpus cluster
 * differently on every load and turn "which cluster is this in?" into a
 * question with no stable answer.
 */
function localMoving(g: Weighted): number[] {
  const size = g.adj.length;
  const community = Array.from({ length: size }, (_, i) => i);
  const total = [...g.degree];
  if (g.volume === 0) return community;

  for (let sweep = 0; sweep < 30; sweep++) {
    let moved = 0;
    for (let v = 0; v < size; v++) {
      const own = nth(community, v);
      // Take v out before scoring, so staying put is judged on the same terms
      // as moving. Leaving it in makes its own community look better than it is
      // by exactly its own degree, and almost nothing ever moves.
      total[own] = nth(total, own) - nth(g.degree, v);

      const weightTo = new Map<number, number>();
      for (const [w, weight] of nth(g.adj, v)) {
        const to = nth(community, w);
        weightTo.set(to, (weightTo.get(to) ?? 0) + weight);
      }

      let best = own;
      let bestGain = (weightTo.get(own) ?? 0) - (nth(total, own) * nth(g.degree, v)) / g.volume;
      for (const [c, weight] of weightTo) {
        const gain = weight - (nth(total, c) * nth(g.degree, v)) / g.volume;
        if (gain > bestGain) {
          bestGain = gain;
          best = c;
        }
      }

      total[best] = nth(total, best) + nth(g.degree, v);
      community[v] = best;
      if (best !== own) moved++;
    }
    if (moved === 0) break;
  }
  return community;
}

/** Renumber a partition to 0..k-1, keeping first-appearance order. */
function compact(community: readonly number[]): { labels: number[]; count: number } {
  const seen = new Map<number, number>();
  const labels = community.map((c) => {
    const had = seen.get(c);
    if (had !== undefined) return had;
    const next = seen.size;
    seen.set(c, next);
    return next;
  });
  return { labels, count: seen.size };
}

/**
 * Cluster the corpus by its links, at every resolution the structure supports.
 *
 * Louvain, run to exhaustion: each level's communities are collapsed into single
 * nodes and clustered again, so level 0 is the finest grouping the links justify
 * and each later level is a coarser reading of the same structure. Returned as a
 * ladder rather than one answer because there is no single right grain — "the
 * recall project" and "everything about speech" are both true, and which one is
 * useful depends on how far out the reader is standing.
 *
 * Memories with no links at all form no cluster: they are returned as
 * singletons, which is an honest depiction of a memory nothing reaches.
 */
export function clusterLevels(names: readonly string[], edges: readonly Edge[]): Cluster[][] {
  const index = new Map(names.map((n, i) => [n, i]));
  const links: [number, number, number][] = [];
  for (const edge of edges) {
    const a = index.get(edge.source);
    const b = index.get(edge.target);
    if (a === undefined || b === undefined || a === b) continue;
    links.push([a, b, 1]);
  }

  const degree = new Array<number>(names.length).fill(0);
  for (const [a, b] of links) {
    degree[a] = nth(degree, a) + 1;
    degree[b] = nth(degree, b) + 1;
  }

  const levels: Cluster[][] = [];
  // Which level-0 node each current super-node contains.
  let members: number[][] = names.map((_, i) => [i]);
  let graph = weightedFrom(names.length, links);

  for (let level = 0; level < 10; level++) {
    const { labels, count } = compact(localMoving(graph));
    // A level that changes nothing is the top: aggregating again would loop.
    if (count === graph.adj.length) break;

    const grouped = Array.from({ length: count }, (): number[] => []);
    members.forEach((owned, i) => nth(grouped, nth(labels, i)).push(...owned));
    levels.push(
      grouped.map((owned) => {
        const sorted = [...owned].sort(
          (a, b) => nth(degree, b) - nth(degree, a) || (nth(names, a) < nth(names, b) ? -1 : 1),
        );
        return { core: nth(names, nth(sorted, 0)), members: sorted.map((i) => nth(names, i)) };
      }),
    );

    // Collapse: one node per community, edges summed, intra-community edges
    // becoming self-loops so the next level still sees how dense each one is.
    const next: [number, number, number][] = [];
    for (let v = 0; v < graph.adj.length; v++) {
      const self = nth(graph.self, v);
      if (self > 0) next.push([nth(labels, v), nth(labels, v), self]);
      for (const [w, weight] of nth(graph.adj, v)) {
        if (w < v) continue;
        next.push([nth(labels, v), nth(labels, w), weight]);
      }
    }
    graph = weightedFrom(count, next);
    members = grouped;
  }

  return levels;
}

/**
 * Memories whose neighbours reach into the most different clusters.
 *
 * These are the corpus's load-bearing joins — remove one and two areas of the
 * work stop being connected. They are not the same as the hubs: a hub is busy
 * inside its own cluster, a bridge is what the walk has to pass through to get
 * anywhere else, and the difference is invisible in a picture where both are
 * just large dots.
 */
export function bridges(
  names: readonly string[],
  edges: readonly Edge[],
  clusterOf: ReadonlyMap<string, number>,
): { name: string; spans: number }[] {
  const reach = new Map<string, Set<number>>();
  const note = (from: string, to: string): void => {
    const c = clusterOf.get(to);
    if (c === undefined) return;
    const set = reach.get(from);
    if (set) set.add(c);
    else reach.set(from, new Set([c]));
  };
  for (const edge of edges) {
    note(edge.source, edge.target);
    note(edge.target, edge.source);
  }
  return names
    .map((name) => ({ name, spans: reach.get(name)?.size ?? 0 }))
    .filter((entry) => entry.spans > 1)
    .sort((a, b) => b.spans - a.spans || a.name.localeCompare(b.name));
}

/**
 * A distinct hue per section, spaced by the golden angle so that neighbouring
 * sections in the legend never get neighbouring hues.
 *
 * Returned as a literal `hsl()` string, NOT a Material system token: those
 * compute to `light-dark(…)`, which canvas cannot parse — and an unparseable
 * `fillStyle` assignment fails *silently*, leaving the previous colour. Data
 * colours are fixed here; only the chrome follows the theme.
 */
export function sectionColour(index: number): string {
  const hue = Math.round((index * 137.508) % 360);
  return `hsl(${hue} 72% 55%)`;
}

/** The colour for a memory with no `## section` — grey, and visibly not a hue. */
export const UNSECTIONED_COLOUR = 'hsl(0 0% 60%)';

/**
 * How many landmark labels to DRAW at most.
 *
 * A budget rather than a degree cutoff. Degree is a property of the corpus, not
 * of the picture, so as the corpus grows the same cutoff labels ever more nodes:
 * at degree >= 10 the live corpus drew ~25 labels that collided into unreadable
 * stacks. A fixed budget keeps the picture legible whatever the corpus does.
 *
 * It bounds what is drawn, not what is considered — see `planLabels`. Bounding
 * the candidates instead spent the budget on labels that were then dropped for
 * colliding, and the live corpus rendered 6 of its 10.
 */
export const LABEL_BUDGET = 10;

/** Half the line box a label occupies, for collision purposes. */
const LABEL_HALF_HEIGHT = 7;

/** Keep text this far inside the canvas edge. */
const EDGE_MARGIN = 4;

/** Gap between a node's circle and its text. */
const LABEL_GAP = 4;

/** Vertical step when a label cannot sit on its node's own line. */
const LABEL_LINE = 16;

/** A node that could be labelled, already projected to screen coordinates. */
export interface LabelCandidate {
  readonly name: string;
  readonly x: number;
  readonly y: number;
  readonly radius: number;
  readonly degree: number;
  /** Labelled whatever its degree — the node under the pointer, or the one
   *  being walked from. Those are what the reader is asking about. */
  readonly pinned: boolean;
}

export interface PlacedLabel {
  readonly name: string;
  readonly x: number;
  readonly y: number;
  readonly width: number;
  /** Drawn to the left of its node because the text would have run off. */
  readonly flipped: boolean;
}

/**
 * What labelling decided — including everything it decided against.
 *
 * The rejections are returned rather than discarded because they are the useful
 * signal: a picture that silently drops nine labels in ten looks the same as one
 * with nothing to say. `scripts/graph-report.mjs` reads these.
 */
export interface LabelPlan {
  readonly drawn: readonly PlacedLabel[];
  /** Dropped: the text ran off the canvas even after flipping to the left. */
  readonly offCanvas: number;
  /** Dropped: would have overprinted a label already placed. */
  readonly collided: number;
  /** Never considered — beyond the budget. */
  readonly overBudget: number;
}

/**
 * Choose which labels to draw and where.
 *
 * Pure, and separated from the canvas on purpose. This is the logic behind the
 * worst bug the graph view has had — ~25 long snake_case names overprinting each
 * other, several running off the right edge mid-word — and while it lived inside
 * the drawing routine it could not be tested at all, because exercising it meant
 * having a real `CanvasRenderingContext2D`.
 *
 * Text measurement stays with the caller as [measure]: only the canvas knows how
 * wide a string renders in the current font, and inventing an approximation here
 * would make the tests agree with a model of text rather than with text.
 */
export function planLabels(
  candidates: readonly LabelCandidate[],
  measure: (text: string) => number,
  canvasWidth: number,
  budget: number = LABEL_BUDGET,
): LabelPlan {
  // Pinned first, unconditionally — not merely "added if the budget was full",
  // which is what this did while it lived in the drawing routine. A pinned node
  // inside the budget was then placed in degree order, so a hub's label could
  // collide with it and drop the very node the reader was pointing at. The
  // comment there claimed these were labelled "whatever their degree"; they were
  // only guaranteed to be *considered*, which is not the same promise.
  const pinned = candidates.filter((c) => c.pinned);
  // Ranked by drawn RADIUS — which is to say by the metric the reader selected —
  // and only then by degree.
  //
  // Degree alone was the rule, and it made the picture contradict itself: size
  // said one thing while the text named another set entirely. Under `reach` the
  // graph labelled a memory used in five projects and left six of the ten
  // widest-reaching ones nameless, every one of them a reference or a feedback.
  // The project_* memories won every label because they are LINK hubs, which is
  // a fact about how the corpus is written, not about how it is used — so the
  // one view built to show the difference was reporting the written structure
  // anyway.
  //
  // The cost is that switching metrics reshuffles the text instead of leaving it
  // put. That is the point: a metric that only resizes dots, while the reader
  // goes on reading the same nine names, has not changed what the picture says.
  // Degree remains the tiebreak, so a view with no usage mined (every radius
  // equal, sized by links) behaves exactly as it did before.
  const ranked = candidates
    .filter((c) => !c.pinned)
    .sort((a, b) => b.radius - a.radius || b.degree - a.degree);
  // The budget caps labels DRAWN, not candidates considered. Slicing the
  // ranked list at `budget` and then losing some of that slice to collisions and
  // canvas edges left the picture quieter than the budget allows, with nothing
  // taking the dropped ones' place: the live corpus asked for 10 and rendered 6.
  // A reader cannot see why, because a label that was never drawn looks exactly
  // like a node that was never important. So the queue is the whole ranking and
  // the loop stops when the budget is FILLED — the next-ranked landmark takes a
  // dropped one's place, which also spreads the text, since the highest-ranked
  // nodes are the ones clustered together and so the ones that lose out.
  const queue = [...pinned, ...ranked];
  let attempted = 0;

  const drawn: PlacedLabel[] = [];
  const pinnedNames = new Set(pinned.map((c) => c.name));
  const pinnedDrawn = () => drawn.filter((d) => pinnedNames.has(d.name)).length;
  const boxes: { x: number; y: number; w: number; h: number }[] = [];
  let offCanvas = 0;
  let collided = 0;

  const overlaps = (box: { x: number; y: number; w: number; h: number }): boolean =>
    boxes.some(
      (d) => box.x < d.x + d.w && box.x + box.w > d.x && box.y < d.y + d.h && box.y + box.h > d.y,
    );

  for (const entry of queue) {
    // Pinned nodes sit OUTSIDE the budget, as they always have — the reader
    // pointed at them.
    if (!entry.pinned) {
      if (drawn.length - pinnedDrawn() >= budget) break;
      attempted++;
    }
    const width = measure(entry.name);
    const gap = entry.radius + LABEL_GAP;

    // Six placements, in falling order of preference: beside the node first,
    // then a line above or below on either side.
    //
    // Trying only two — right, else flipped left — threw away half the budget on
    // the live corpus: 5 of 10 labels drawn, 5 lost to collisions, because the
    // highest-degree nodes are the ones clustered together and so are exactly the
    // ones whose labels compete. A line's offset is small enough that the label
    // still reads as belonging to its node, and recovers most of them.
    let placed: PlacedLabel | null = null;
    for (const dy of [0, -LABEL_LINE, LABEL_LINE]) {
      for (const flipped of [false, true]) {
        // Beside the node is preferred, but only where the text actually fits.
        const wouldOverrun = entry.x + gap + width > canvasWidth - EDGE_MARGIN;
        if (!flipped && wouldOverrun) continue;
        const x = flipped ? entry.x - gap - width : entry.x + gap;
        if (x < EDGE_MARGIN) continue;
        const y = entry.y + dy;
        const box = { x, y: y - LABEL_HALF_HEIGHT, w: width, h: LABEL_HALF_HEIGHT * 2 };
        if (overlaps(box)) continue;
        boxes.push(box);
        placed = { name: entry.name, x, y, width, flipped };
        break;
      }
      if (placed) break;
    }

    if (placed) {
      drawn.push(placed);
      continue;
    }
    // Nothing fitted. Distinguish "no room on the canvas" from "every position
    // was taken", because they call for different fixes — a wider margin versus
    // a smaller budget.
    const fitsSomewhere =
      entry.x + gap + width <= canvasWidth - EDGE_MARGIN || entry.x - gap - width >= EDGE_MARGIN;
    if (fitsSomewhere) {
      collided++;
    } else {
      offCanvas++;
    }
  }

  return {
    drawn,
    offCanvas,
    collided,
    // What was never even tried, now that the loop keeps going until the budget
    // is filled: the ranking's tail, not the slice's remainder.
    overBudget: ranked.length - attempted,
  };
}

/**
 * One dot in the overview: a group standing for many memories.
 *
 * `key` is the grouping's own name for it — an authored `##` heading, a derived
 * cluster's core, whatever the caller grouped by. This module does not care
 * which; see {@link groupGraph} for why that is deliberate.
 */
export interface GroupNode {
  readonly key: string;
  /** Members, most-connected first — so `members[0]` is {@link GroupNode.core}. */
  readonly members: readonly string[];
  /**
   * The most-connected member, and the REAL memory this group's dot stands on.
   *
   * This is what lets an overview stay made of memories. A group is not a
   * memory — it has no description, teaser or role — so a dot invented for it
   * would break the moment anyone clicked it, which is the failure this repo
   * keeps recording. Anchoring the dot on a member that genuinely exists means
   * hit-testing, the detail panel and walking all keep working unchanged, and
   * clicking a region takes you into it rather than nowhere.
   *
   * Same definition as {@link Cluster.core}, and named after a member rather
   * than by summarising them for the same reason: "the dev-lint region" is
   * checkable, "tooling and quality" is not.
   */
  readonly core: string;
  /**
   * Links whose two ends are both inside this group.
   *
   * Kept because a group's INTERNAL density is what says whether it is a real
   * region or a bag: 40 members holding each other together and 40 that merely
   * share a heading look identical from the member count alone.
   */
  readonly internal: number;
}

/** An aggregated link between two groups, and how many memory links it stands for. */
export interface GroupEdge {
  readonly source: string;
  readonly target: string;
  readonly weight: number;
}

export interface GroupGraph {
  readonly nodes: readonly GroupNode[];
  readonly edges: readonly GroupEdge[];
  /**
   * Memories the grouping placed nowhere.
   *
   * Counted and named, never quietly bucketed. Measured: 389 of
   * 734 memories carry no authored `##` section, because the index holds 349
   * entries for a 734-memory corpus and memview#1210 has now CLOSED the index at
   * its ceiling — so this is a majority, and a permanent one.
   *
   * Inventing a home for them is a decision about what the overview is FOR
   * (memview#1306) and is not this function's to make: a caller that wants them
   * as one "unindexed" dot can add it, and a caller using a grouping that covers
   * everything gets an empty list.
   */
  readonly ungrouped: readonly string[];
}

/**
 * Collapse the memory graph into one node per group, for the overview.
 *
 * The grouping is a PARAMETER, not a choice made here. memview#1306 has an
 * open question about whether the overview's dots come from MEMORY.md's authored
 * `##` headings — a top level a human writes and can override — or from the
 * derived link clusters, which cover the whole corpus but impose an algorithm's
 * opinion. Measured: authored covers 47%, derived covers all of it, and the two
 * agree 55% of the time. This is written to be correct under either answer, so
 * the question can be settled without rewriting it.
 *
 * A self-link is internal; a link to an ungrouped memory is neither. Both
 * fold into the cross-group count by accident if unhandled, which would draw a
 * group as connected to something the reader cannot follow.
 *
 * Edges are undirected and deduplicated by ordered pair: the overview says "these
 * two regions are related, and this strongly". Direction is a property of an
 * individual citation and averages to noise at this scale.
 */
export function groupGraph(
  names: readonly string[],
  edges: readonly Edge[],
  groupOf: (name: string) => string | null,
): GroupGraph {
  const members = new Map<string, string[]>();
  const ungrouped: string[] = [];
  const keyOf = new Map<string, string>();
  for (const name of names) {
    const key = groupOf(name);
    if (key === null) {
      ungrouped.push(name);
      continue;
    }
    keyOf.set(name, key);
    const bucket = members.get(key);
    if (bucket) bucket.push(name);
    else members.set(key, [name]);
  }

  const internal = new Map<string, number>();
  // The pair is carried in the VALUE, not encoded into the key. Packing it
  // into the key means unpacking it again, and every way of doing that either
  // asserts a shape back out of `any` — which `no-unsafe-type-assertion` refuses,
  // correctly — or picks a separator that a group name is free to contain. A
  // group name here is an authored `##` heading, so it holds spaces already.
  const between = new Map<string, GroupEdge>();
  for (const edge of edges) {
    const a = keyOf.get(edge.source);
    const b = keyOf.get(edge.target);
    // One end outside every group: it belongs to no pair, and counting it
    // anywhere overstates a connection nobody can follow.
    if (a === undefined || b === undefined) continue;
    if (a === b) {
      internal.set(a, (internal.get(a) ?? 0) + 1);
      continue;
    }
    const [source, target] = a < b ? [a, b] : [b, a];
    // A NUL separator, spelled as an ESCAPE. A space would collide — a group
    // key here is an authored `##` heading and `Rules — code & verify` holds
    // several — but a raw NUL byte in the source is invisible to every reader and
    // to grep.
    const id = `${source}\u0000${target}`;
    const seen = between.get(id);
    if (seen) between.set(id, { source, target, weight: seen.weight + 1 });
    else between.set(id, { source, target, weight: 1 });
  }

  // Degree over the WHOLE graph, not within the group: the core is the member a
  // reader is most likely to recognise, and its standing comes from every link it
  // has, not only the ones that happen to stay inside this region.
  const degree = new Map<string, number>();
  for (const edge of edges) {
    for (const end of [edge.source, edge.target]) {
      if (keyOf.has(end)) degree.set(end, (degree.get(end) ?? 0) + 1);
    }
  }
  const nodes: GroupNode[] = [...members.entries()]
    .map(([key, ms]) => {
      // Most-connected first, name as the tiebreak so the core does not depend on
      // which memory the API happened to list first.
      const ordered = [...ms].sort(
        (a, b) => (degree.get(b) ?? 0) - (degree.get(a) ?? 0) || a.localeCompare(b),
      );
      return { key, members: ordered, core: nth(ordered, 0), internal: internal.get(key) ?? 0 };
    })
    .sort((x, y) => y.members.length - x.members.length || x.key.localeCompare(y.key));

  const groupEdges: GroupEdge[] = [...between.values()].sort(
    (x, y) => y.weight - x.weight || x.source.localeCompare(y.source),
  );

  return { nodes, edges: groupEdges, ungrouped };
}

/**
 * Marks a group name this code invented, as opposed to one the user wrote.
 *
 * The two kinds of dot must stay tellable apart. An authored `##` heading
 * is a claim a person made and maintains; a derived group is a clustering's
 * opinion, and `feedback_no_user_edits_of_algorithm_output` says he does not
 * hand-edit those. A picture that presented them identically would invite exactly
 * that — correcting an algorithm's guess as though it were his own filing.
 */
export const DERIVED_PREFIX = 'derived: ';

/**
 * What MEMORY.md puts between a section and its refinement: `Rules — code & verify`.
 */
const SECTION_SPLIT = ' — ';

/**
 * What to call each region on screen, keyed by the region's own key.
 *
 * A heading is written once in MEMORY.md, where it sits above its list and is
 * read in isolation. On the overview five of the `Rules` family are adjacent
 * dots, and at label size the shared `Rules — ` is most of the characters in
 * four of them — so even when two are drawn the eye cannot tell which is which.
 *
 * Shortened only when the parent is a region of its own. Then the family
 * still reads as one — `Rules` beside `code & verify` — and the context the
 * prefix carried is on screen rather than deleted. A heading whose parent is not
 * drawn keeps its full name, because nothing else would supply it.
 */
export function regionLabels(keys: readonly string[]): Map<string, string> {
  const all = new Set(keys);
  const labels = new Map<string, string>();
  for (const key of keys) {
    const at = key.indexOf(SECTION_SPLIT);
    const parent = key.slice(0, at);
    const rest = key.slice(at + SECTION_SPLIT.length);
    labels.set(key, at > 0 && rest !== '' && all.has(parent) ? rest : key);
  }
  return labels;
}

/**
 * Where each memory belongs in the overview: the authored section if it has one,
 * otherwise the derived cluster it fell into.
 *
 * Why a hybrid at all, measured on the live 734-node corpus. The
 * authored `##` headings cover 47% of memories — `section` is assigned by walking
 * MEMORY.md, which indexes 349 of 734 — and memview#1210 has now CLOSED the index
 * at its ceiling, so the uncovered majority is permanent and grows. The four
 * candidate shapes were measured before this was written:
 *
 *     authored only              15 groups, 389 memories drawn NOWHERE
 *     authored + one catch-all   16 groups, catch-all holds 389 — 6x the next,
 *                                and owns the three strongest links in the picture
 *     derived throughout         14 groups, covers all, but is the
 *                                algorithm-imposed top level that was
 *                                deliberately rejected
 *     hybrid (this)              29 groups, covers all, largest 63, no blob
 *
 * Its cost, stated rather than discovered later: 29 groups and 202 edges,
 * against a `READABLE_CLUSTERS` target that picks the 20-rung on this corpus. If
 * the picture is too dense the lever is `rung` below — NOT falling back to a
 * shape that hides half the corpus.
 *
 * `rung` selects which level of {@link clusterLevels} names the derived groups;
 * the default is the coarsest, which on this corpus is 14 and closest to the
 * authored hierarchy's 15.
 */
export function hybridGroups(
  names: readonly string[],
  edges: readonly Edge[],
  sectionOf: (name: string) => string | null,
  rung?: number,
): Map<string, string> {
  const levels = clusterLevels(names, edges);
  // The coarsest rung by default. `levels` is never empty for a non-empty graph,
  // but an empty corpus must not index into nothing.
  const chosen = levels.length === 0 ? [] : (levels[rung ?? levels.length - 1] ?? []);
  const derived = new Map<string, string>();
  for (const cluster of chosen) {
    for (const member of cluster.members) {
      derived.set(member, `${DERIVED_PREFIX}${cluster.core}`);
    }
  }

  const of = new Map<string, string>();
  for (const name of names) {
    const authored = sectionOf(name);
    if (authored !== null && authored !== '') {
      of.set(name, authored);
      continue;
    }
    const fallback = derived.get(name);
    // A memory in NO cluster and NO section still needs a home, or the overview
    // silently loses it — which is the failure the authored-only shape was
    // rejected for. A singleton cluster is the honest answer: it belongs with
    // nothing, and saying so is the point.
    of.set(name, fallback ?? `${DERIVED_PREFIX}${name}`);
  }
  return of;
}
