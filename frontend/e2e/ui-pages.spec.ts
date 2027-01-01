import { expect, test, type Page } from '@playwright/test';
import { screens } from '@xinutec/ui-harness/routes';

import ROUTES from './routes.json';
import type {
  AgentsResult,
  Card,
  CorpusRead,
  Evidence,
  GraphData,
  IndexPage,
  Me,
  MemoryMeta,
  MemoryPage,
  SearchResult,
  SubjectPage,
  Timeline,
} from '../src/app/models';
// The fleet-shared harness, published as @xinutec/ui-harness (source repo
// ~/Code/ui-harness). Ships compiled JS, so it loads straight from node_modules.
import {
  expectBackGoesUp,
  expectIconFontLoaded,
  expectCleanLayout,
  expectCanvasLegible,
  expectRecoversFromMissingBundle,
  expectUpInTheBar,
  expectViewportIsPhone,
} from '@xinutec/ui-harness';

/**
 * L2 phone-width layout harness for memview. Render the real screens at a Pixel
 * viewport with the backend mocked and BUSY data, and assert the failure classes
 * that read fine in source and only show on a real phone:
 *   1. no two pieces of rendered text collide, and
 *   2. nothing spills past the right edge.
 *
 * The at-risk spots here are specific to this app: memory names are long
 * unbreakable snake_case tokens (`project_health_verified_core_lean`), the
 * index is dense `·`-separated link runs, and memory bodies carry fenced code
 * and tables that must scroll inside themselves rather than widening the page.
 */

const ME = { user_id: 'user', display_name: 'User', auth_enabled: true } satisfies Me;

/** The index as the backend renders it: dense interpunct-separated link runs
 *  with long slugs — the real MEMORY.md shape. */
const INDEX = {
  html: `<h1>Memory index</h1>
<p>Teasers only — OPEN the file before citing.</p>
<h2>Infrastructure &amp; data services</h2>
<ul><li><a href="/m/project_health_verified_core_lean">Lean verified core: matcher ported + Viterbi-argmax flagship wired into prod</a> · <a href="/m/reference_nixos_2605_dbus_broker_wedge">NixOS 26.05 dbus-broker wedge</a> · <a href="/m/project_fleet_firewall_hardening">firewall hardening (kubelet pending)</a> · <a href="/m/reference_launchd_tcc_external_volume">launchd + /Volumes/Backup: spawn exit 78</a></li></ul>`,
  count: 284,
} satisfies IndexPage;

/** One row per `mtype`, so every filter chip has something to show. These are
 *  real index rows — the layout only gets stressed honestly by real slug
 *  lengths and real teaser widths. Keep them to the *technical* end of the
 *  corpus: this file is committed, and a `user_`/`feedback_` teaser about the
 *  person rather than the work has no business travelling with the source. */
const LEAN = {
  name: 'project_health_verified_core_lean',
  description: 'Lean 4 port of the health matcher — bit-exact against the TypeScript quant twin',
  mtype: 'project',
  modified: '2026-07-20T09:00:00Z',
  teaser: null,
  role: null,
  created: '2026-06-01T09:00:00Z',
} satisfies MemoryMeta;
const LAUNCHD = {
  name: 'reference_launchd_tcc_external_volume',
  description:
    'launchd jobs on /Volumes/Backup die with spawn exit 78; the child exec HANGS in dyld',
  mtype: 'reference',
  modified: '2026-07-11T09:00:00Z',
  teaser: null,
  role: null,
  created: '2026-06-01T09:00:00Z',
} satisfies MemoryMeta;
const MAGIC = {
  name: 'feedback_no_magic_strings_use_upstream_taxonomy',
  description:
    "Don't hard-code a magic string from another service; use/extend its taxonomy at the source",
  mtype: 'feedback',
  modified: '2026-07-02T09:00:00Z',
  teaser: null,
  role: null,
  created: '2026-06-01T09:00:00Z',
} satisfies MemoryMeta;
const CYCLING = {
  name: 'user_cycling',
  description: '"cycling" from the classifier is a misclassification',
  mtype: 'user',
  modified: '2026-06-28T09:00:00Z',
  teaser: null,
  role: null,
  created: '2026-06-01T09:00:00Z',
} satisfies MemoryMeta;
const MEMORIES = [LEAN, LAUNCHD, MAGIC, CYCLING] satisfies MemoryMeta[];

/** The same memories as a list shows them: by title, under a subject. */
const card = (of: MemoryMeta, title: string, subject: string, reads: number): Card => ({
  name: of.name,
  title,
  description: of.description,
  subject,
  mtype: of.mtype,
  reads,
  created: of.created,
});
const CARDS = [
  card(LEAN, 'Verified core Lean', 'health', 412),
  card(LAUNCHD, 'launchd on an external volume', 'mac', 96),
  card(MAGIC, "No magic strings: use the upstream project's taxonomy", 'code', 7),
  card(CYCLING, 'Cycling', 'health', 1),
];

/** A memory page with everything that can crowd the column: a long title,
 *  a long description, prose with inline code, a fenced block, a table, and
 *  connections over several subjects. */
const MEMORY_PAGE = {
  ...card(
    LEAN,
    'A startup migration longer than the liveness probe restarts the pod',
    'health',
    412,
  ),
  modified: LEAN.modified,
  written_by: 'health',
  readers: [
    { session: 'health', reads: 321 },
    { session: '6f7c2f11-0000-4000-8000-000000000002', reads: 60 },
    { session: 'memview', reads: 31 },
  ],
  near: CARDS,
  html: `<p>The <strong>verified core</strong> is a Lean 4 port of the walk matcher, proved
bit-exact against the BigInt quant twin. Run it with <code>LEAN_PASSES=1</code>.</p>
<pre><code>nix develop -c lake build &amp;&amp; ./verified_cli match --serve --timeout 30000ms</code></pre>
<table><thead><tr><th>pass</th><th>tenants</th><th>status</th></tr></thead>
<tbody><tr><td>rejectSpikes</td><td>5</td><td>serving</td></tr></tbody></table>
<blockquote><p>739 verified calls, golden byte-identical under on.</p></blockquote>`,
} satisfies MemoryPage;

const SUBJECT = {
  name: 'health',
  kind: 'project',
  about: 'Where you were, how you slept and what your body did, and the program that works it out.',
  memories: CARDS,
  near: ['checking', 'choices', 'deploying', 'lean', 'databases', 'you'].map((subject, i) => ({
    subject,
    links: 40 - i,
  })),
  readers: MEMORY_PAGE.readers,
} satisfies SubjectPage;

const SEARCH = {
  hits: [
    {
      ...LEAN,
      snippet:
        '…proved bit-exact against the BigInt quant twin; the flip gate records accepted deltas rather than silently breaking golden byte-identity…',
      score: 12.4,
    },
    {
      ...LAUNCHD,
      snippet:
        '…launchd + /Volumes/Backup: spawn exit 78; the child exec HANGS in dyld before main…',
      score: 7.9,
    },
  ],
  relaxed: false,
} satisfies SearchResult;

/**
 * Agents at the sizes the real artefact reaches, because the totals line is a
 * run of numbers and words that only collides once the numbers are wide. Taken
 * from the live figures: five digits of shell reads, four of maybes, and the
 * whole provenance phrase after them. The second agent carries no maybes at all,
 * so both branches of the template are on screen at once.
 */
const AGENTS = {
  generated: '2026-08-07T12:00:00Z',
  renames: {},
  commits: 3120,
  unattributed: 402,
  agents: [
    {
      name: 'health',
      transcripts: 41,
      delegated: 18,
      sessions: ['a'],
      paths: { 'health/src/geo/annotate-road-matches.ts': { reads: 4820, edits: 3110 } },
      shell_paths: {
        'health/src/geo/velocity.ts': {
          reads: 21689,
          edits: 4114,
          maybe_reads: 1942,
          maybe_edits: 203,
        },
      },
      remote_paths: { 'odin:/etc/nixos/configuration.nix': { reads: 312, edits: 44 } },
      commit_lines: {
        'health/src/geo/velocity.ts': { added: 38104, deleted: 12960, commits: 214 },
      },
      commits: 214,
      reads: { health: 4820 },
      writes: { health: 3110 },
      memories: { project_health_verified_core_lean: { reads: 96, edits: 41 } },
      recent_reads: { health: 12 },
      recent_writes: { health: 9 },
      first: '2026-06-01T00:00:00Z',
      last: '2026-08-07T00:00:00Z',
    },
    {
      name: 'utterance',
      transcripts: 6,
      delegated: 0,
      sessions: ['b'],
      paths: { 'utterance/src/voice/tonnetz.ts': { reads: 210, edits: 88 } },
      shell_paths: {},
      remote_paths: {},
      commit_lines: {},
      commits: 0,
      reads: { utterance: 210 },
      writes: { utterance: 88 },
      memories: { project_utterance_chord_dwell: { reads: 14, edits: 2 } },
      recent_reads: { utterance: 3 },
      recent_writes: { utterance: 2 },
      first: '2026-07-19T00:00:00Z',
      last: '2026-08-05T00:00:00Z',
    },
  ],
} satisfies AgentsResult;

/** A graph shaped like the real one: three groups that link densely inside
 *  themselves and thinly across, so the clustering has something to find and the
 *  legend has more than one row. Long slugs throughout — a cluster is named
 *  after its most-connected member, so the legend carries the same unbreakable
 *  snake_case tokens the rest of the app does. */
const GRAPH_SECTIONS = [
  'Infrastructure & data services',
  'Rules — deploy & infra ops',
  'health-sync',
];
const GRAPH = {
  sections: GRAPH_SECTIONS,
  nodes: Array.from({ length: 12 }, (_, i) => ({
    name: `project_health_verified_core_lean_${i}`,
    description: 'Lean 4 port of the health matcher — bit-exact against the quant twin',
    mtype: i % 2 === 0 ? 'project' : 'feedback',
    modified: '2026-07-20T09:00:00Z',
    teaser: null,
    role: null,
    created: '2026-06-01T09:00:00Z',
    // One memory deliberately carries no section: the index links it above any
    // `##` heading, and the legend has to say so rather than inventing a bucket.
    section: i === 11 ? null : (GRAPH_SECTIONS[i % GRAPH_SECTIONS.length] ?? null),
    size: 1800 + i * 3200,
    in_degree: i === 0 ? 9 : 1,
    out_degree: i === 0 ? 3 : 1,
  })),
  // Usage is what the size selector reads. Varied on purpose: one memory
  // heavily used, one never touched, so "used" and "fresh" draw differently and
  // a control that silently did nothing would show up as an unchanged picture.
  usage: Object.fromEntries(
    Array.from({ length: 12 }, (_, i) => [
      `project_health_verified_core_lean_${i}`,
      {
        sessions: i === 0 ? 11 : i % 4,
        turns: i === 0 ? 180 : i * 3,
        reads: i % 3,
        edits: i === 0 ? 40 : i,
        last: i === 11 ? null : `2026-07-${String(10 + i).padStart(2, '0')}T09:00:00Z`,
        projects: {},
      },
    ]),
  ),
  edges: [
    // Three dense groups of four…
    ...[0, 4, 8].flatMap((base) =>
      [
        [base, base + 1],
        [base + 1, base + 2],
        [base + 2, base + 3],
        [base + 3, base],
        [base, base + 2],
      ].map(([a, b]) => ({
        source: `project_health_verified_core_lean_${a}`,
        target: `project_health_verified_core_lean_${b}`,
        relation: null,
      })),
    ),
    // …joined by two single links, which is what makes them separable at all.
    {
      source: 'project_health_verified_core_lean_0',
      target: 'project_health_verified_core_lean_4',
      relation: null,
    },
    {
      source: 'project_health_verified_core_lean_4',
      target: 'project_health_verified_core_lean_8',
      relation: null,
    },
  ],
  as_of: '2026-07-20T09:00:00Z',
  affinities: [],
} satisfies GraphData;

/**
 * A timeline page whose every row is a wrapping risk at 390px: a minute, a
 * session name, a kind, a repository, a machine, a fold count and a verdict —
 * seven facts on one line. The session card in the console wrapped on exactly
 * four of those.
 */
const DOING = {
  moments: [
    {
      at: 29_412_600,
      agent: 'health',
      project: 'health',
      kind: 'test',
      n: 14,
      verdict: 'failed',
      effects: 936,
      episode: 0,
    },
    {
      at: 29_412_580,
      // A session that was never named shows its id, 36 characters of it.
      agent: '6f7c2f11-0000-4000-8000-000000000002',
      project: 'health-sync-backend',
      kind: 'build',
      n: 1,
      verdict: 'ok',
      episode: 0,
      // The empty case, which is 12.6% of the live artefact and was the first
      // row the user happened to tap. It must SAY so on the row.
      effects: 0,
    },
    {
      // A turn that was a TOOL call, not a shell command — the timeline
      // takes those, and `delegate` is the longest of the new kinds.
      at: 29_412_560,
      agent: 'memview',
      project: 'memview',
      kind: 'delegate',
      n: 1,
      verdict: 'ok',
      effects: 0,
      // A one-moment instruction, which is the shape that reads worst if the
      // header says "0 minutes" rather than "under a minute".
      episode: 1,
    },
    {
      // Work on another machine, and a verdict that is neither ok nor failed.
      at: 29_412_540,
      agent: 'fleet',
      project: 'xinutec-infra',
      host: 'isis.xinutec.org',
      kind: 'deploy',
      n: 3,
      verdict: 'unknown',
      effects: 7,
    },
  ],
  // The real strip, at the real magnitude. This was four short chips and
  // a five-digit total, and the page draws eight — one of them `version
  // control`, fifteen characters and the only two-word kind there is — beside a
  // six-digit count. A fixture narrower than reality cannot fail the width
  // checks below, which is the one thing it is here to do. Measured after tool
  // calls joined the shell in the timeline.
  summary: [
    ['inspect', 269_190],
    ['edit', 174_491],
    ['search', 122_078],
    ['run', 74_287],
    ['version control', 41_525],
    ['observe', 31_715],
    ['build', 17_941],
    ['test', 13_025],
  ],
  total: 769_652,
  failed: 19_517,
  // An episode commonly begins above the page and ends below it, which is
  // why one here holds more moments than the page shows and starts before its
  // first row. A fixture whose episodes fitted inside the page would never
  // exercise the case the header exists to state.
  episodes: [
    { agent: 'health', at: 29_412_400, until: 29_412_600, n: 63 },
    { agent: 'memview', at: 29_412_560, until: 29_412_560, n: 1 },
  ],
} satisfies Timeline;

/** What one turn did — including the two things a summary would drop. */
const EFFECTS = {
  effects: [
    {
      at: 29_412_600,
      agent: 'health',
      // The wire's letter, not the word. This fixture said `'wrote'` and the
      // test passed, because `models.ts` had been written from the same wrong
      // assumption — a fixture agreeing with the code is not evidence about the
      // wire. dev-lint's wire-mirror check is what caught it.
      did: 'w',
      path: 'health/packages/health-sync-backend/src/decode/quantiseLegCost.ts',
      command:
        "sed -i '' 's/Math.round/Math.floor/' packages/health-sync-backend/src/decode/quantiseLegCost.ts",
      // And `reached` repeated that mistake, four lines under the warning
      // about it. It said `true`; the wire sends `'a'`. Both are truthy, so
      // the template's `!e.reached` could never fire in production — while this
      // fixture's `false` below made the assertion at the bottom of this file
      // pass regardless. A green check over a marker that had never once drawn
      //. The `did` field was corrected and this one was not.
      reached: 'a',
      verdict: 'ok',
      certain: true,
    },
    {
      at: 29_412_600,
      agent: 'health',
      did: 's',
      pattern: 'packages/**/*.spec.ts',
      // A command after `&&` runs only if what preceded it worked, and an
      // unrecorded outcome cannot say whether it did — so `Verdict::admits`
      // refuses it and this is the row that must draw *may not have run*.
      command: 'pnpm run verify && grep -rn quantiseLegCost packages/**/*.spec.ts',
      reached: 's',
      verdict: 'unknown',
      certain: false,
    },
    {
      // The subject nobody could name. Drawn, never dropped.
      at: 29_412_600,
      agent: 'health',
      did: 'u',
      command: 'nix develop --command bash -c "$(cat /tmp/step.sh)"',
      reached: 'a',
      verdict: 'ok',
      certain: true,
    },
    {
      // The subject the text LOCATED but did not name.
      // It carries a `path` like a resolved row does, which is the whole trap:
      // drawn bare it would read as a `wc` of the directory itself.
      at: 29_412_600,
      agent: 'health',
      did: 'l',
      path: '/Users/example/Code/health/src',
      command: 'wc -l src/$name.ts',
      reached: 'a',
      verdict: 'ok',
      certain: true,
    },
  ],
  total: 41,
  unnamed: 12,
} satisfies Evidence;

/** Mock every backend call. Catch-all FIRST — Playwright runs handlers
 *  last-registered-first. */

/**
 * The corpus survey, at the real widths that stress this page.
 *
 * Taken from the real artefact and then de-identified, not invented. The
 * three things that can break the layout are all length: a shape label that is a
 * prose phrase ("run a program on another machine (no shell)"), an absolute path
 * deeper than a phone is wide, and an opaque subject that is a whole command
 * substitution. Shorter stand-ins would pass and prove nothing.
 */
const READING = {
  corpus_at: 1787441804,
  calls: 294504,
  unparsed: 102,
  commands: 2446441,
  unrolled: 969629,
  handled: 2426368,
  unhandled: 20073,
  local: 2475,
  from_a_variable: 307,
  understood: 99.17950197858849,
  reads: 411961,
  writes: 76766,
  distinct_paths: 37747,
  always: 354612,
  on_success: 73664,
  sometimes: 60451,
  certain: 425085,
  unnamed: 23455,
  opaque: 4.579426844363917,
  unnamed_by_word: 9475,
  unnamed_bounded: 942,
  unnamed_located: 611,
  unnamed_computed: 11139,
  unnamed_python_set: 2719,
  unnamed_javascript: 489,
  refused_here: 921,
  table_reads: 2747,
  table_writes: 264,
  distinct_tables: 151,
  tables: [
    { name: 'report', reads: 331, writes: 0 },
    // A qualified name is a distinct subject from its bare form, and both are
    // real — `health.hrv_intraday` and `hrv_intraday` are counted apart.
    { name: 'health.hrv_intraday', reads: 64, writes: 0 },
    { name: 'location_equipment_option', reads: 0, writes: 14 },
  ],
  sql: [
    { name: 'select', n: 2432 },
    { name: 'drop', n: 76 },
  ],
  doing: [
    { name: 'nothing with files', n: 1072884 },
    { name: 'read', n: 432923 },
    { name: 'reach another machine (ssh, kubectl exec)', n: 54780 },
    { name: 'run a program on another machine (no shell)', n: 3096 },
    { name: 'not understood', n: 20073 },
    { name: 'move', n: 578 },
  ],
  renames: 578,
  busiest: [
    {
      name: '/home/example/Code/memview/frontend/projects/console-web/e2e/ui-pages.spec.ts',
      reads: 5414,
      writes: 33,
    },
    { name: 'MEMORY.md', reads: 381, writes: 262 },
  ],
  writers: [{ name: 'python', reads: 21276, writes: 12772 }],
  hosts: [{ name: 'odin', reads: 14863, writes: 974 }],
  unread: [
    { name: 'k3s', n: 1215 },
    { name: 'verified_cli', n: 336 },
  ],
  // Both of the lists that can never be worked, because the page draws
  // them beside the worklist and the distinction is the whole point. Without
  // them in the fixture the blocks never render and a change to either passes
  // unseen — which is how this test read for as long as `local` was absent.
  local_names: [
    { name: 'probe', n: 418 },
    { name: 'render', n: 162 },
  ],
  variable_names: [
    { name: '$ADB', n: 77 },
    { name: '$BIN', n: 39 },
  ],
  opaque_words: [
    { name: '$f', n: 2378 },
    { name: '$(find InstantUpload -name "$f" | head -1)', n: 96 },
  ],
} satisfies CorpusRead;

async function mockApi(page: Page): Promise<void> {
  await page.route('**/api/**', (r) => r.fulfill({ status: 204, body: '' }));
  await page.route('**/api/me', (r) => r.fulfill({ json: ME }));
  await page.route('**/api/index', (r) => r.fulfill({ json: INDEX }));
  await page.route('**/api/memories', (r) => r.fulfill({ json: MEMORIES }));
  await page.route('**/api/subject/**', (r) => r.fulfill({ json: SUBJECT }));
  await page.route('**/api/memory/**', (r) => r.fulfill({ json: MEMORY_PAGE }));
  await page.route('**/api/graph', (r) => r.fulfill({ json: GRAPH }));
  await page.route('**/api/search**', (r) => r.fulfill({ json: SEARCH }));
  await page.route('**/api/agents', (r) => r.fulfill({ json: AGENTS }));
  await page.route('**/api/doing**', (r) => r.fulfill({ json: DOING }));
  await page.route('**/api/effects**', (r) => r.fulfill({ json: EFFECTS }));
  await page.route('**/api/reading', (r) => r.fulfill({ json: READING }));
}

/** Intended horizontal scrollers, by route, for the every-route check below. */
const SCROLLERS: Readonly<Record<string, string[]>> = {
  '/m/:name': ['.md-content pre', '.md-content table'],
};

/** Every screen in the route table (`routes.json`), not only those a test above opens. */
for (const { route, url } of screens(ROUTES.routes, {
  name: 'project_health_verified_core_lean',
  subject: 'health',
})) {
  test(`back from ${route} as the first screen goes up`, async ({ page }) => {
    await mockApi(page);
    await expectBackGoesUp(page, url);
  });
  test(`${route} lays out cleanly @ phone width`, async ({ page }, testInfo) => {
    await mockApi(page);
    await page.goto(url);
    await page.waitForLoadState('networkidle');
    await expect(page.locator('ui-scaffold h1')).not.toBeEmpty();
    await expectCleanLayout(page, testInfo, { allow: SCROLLERS[route] ?? [] });
  });
}

// The checker-checker: fail loudly here if the device preset is ever lost and
// the "phone width" suite silently runs at desktop width.
test('the suite really runs at phone geometry', async ({ page }) => {
  await mockApi(page);
  await page.goto('/');
  await expectViewportIsPhone(page);
});

// A service worker can serve an index naming a bundle a later deploy removed, and
// the app's own recovery is inside that bundle. The recovery is inline in
// `src/index.html`; this is the check that it is there and works.
test('a bundle a deploy removed reloads into the app, not a blank screen', async ({ page }) => {
  await mockApi(page);
  await expectRecoversFromMissingBundle(page, '/', 'text=Memory index');
});

test('index — dense link runs lay out cleanly @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.goto('/');
  await page.getByText('Memory index').waitFor();
  // The toolbar is where an icon-font fallback shows up as a literal word —
  // now "menu", since the destinations moved inside it and a closed mat-menu
  // renders nothing.
  await expectIconFontLoaded(page);
  await expectCleanLayout(page, testInfo);
});

/**
 * Fenced code and wide tables in a memory body scroll horizontally BY DESIGN —
 * a shell command must not be reflowed to be readable. They're named explicitly
 * (the harness refuses to infer this from overflow-x, since overflow-y: auto
 * silently computes overflow-x to auto and would exempt half the page). The
 * containers themselves are still checked: only what scrolls INSIDE them is
 * allowed past the edge, so a `pre` that fails to clip still fails here.
 */
const MD_SCROLLERS = ['.md-content pre', '.md-content table'];

test('memory page — long title, readers, connections, code, table @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/m/project_health_verified_core_lean');
  await page.getByRole('heading', { name: MEMORY_PAGE.title }).waitFor();
  await expectUpInTheBar(page);
  await page.getByText('Connected to 4 others, in').waitFor();
  await expectCleanLayout(page, testInfo, { allow: MD_SCROLLERS });
  // A subject's connected memories are in place, under it.
  await page.getByRole('option', { name: 'health' }).click();
  await expect(page.locator('app-memory-row')).toHaveCount(2);
  await expectCleanLayout(page, testInfo, { allow: MD_SCROLLERS });
});

/** One memory leads to another in the same view, which the router keeps: without
 *  the reset, the next one opens as far down as the last was read. */
test('memory page — the next memory starts at its top @ phone width', async ({ page }) => {
  await mockApi(page);
  await page.goto('/m/project_health_verified_core_lean');
  await page.getByRole('option', { name: 'mac' }).click();
  const view = page.locator('app-memory-view');
  await view.evaluate((el) => (el.scrollTop = 100));
  await expect.poll(() => view.evaluate((el) => el.scrollTop)).toBe(100);
  await page.locator('app-memory-row a').click();
  await page.waitForURL('**/m/reference_launchd_tcc_external_volume');
  await expect.poll(() => view.evaluate((el) => el.scrollTop)).toBe(0);
});

test('subject page — long titles beside counts, groups by type @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/s/health');
  await page.getByText('Read most by').waitFor();
  await expect(page.getByRole('heading', { level: 2 })).toHaveText([
    'About you',
    'What it is and where it stands',
    'How you want it done',
    'How things work',
  ]);
  await expectUpInTheBar(page);
  await expectCleanLayout(page, testInfo);
});

test('all list — type filters + long slugs @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.goto('/all');
  // A single-choice toggle group, which Material exposes as radios.
  const reference = page.getByRole('radio', { name: 'reference', exact: true });
  await reference.waitFor();
  await page.getByText('user_cycling').waitFor();
  await expectCleanLayout(page, testInfo);
  await reference.click();
  await expect(reference).toBeChecked();
  await expect(
    page.getByText('user_cycling'),
    'a user memory under the reference filter',
  ).toHaveCount(0);
});

/**
 * The agents page was the only one the harness never looked at, and it is the
 * densest text on the site: a totals line of five numbers and four phrases, then
 * a project row carrying a bar, two counts, a shell aside, an uncertainty aside
 * and a line delta. Every one of those is a wrapping risk at 390px.
 */
test('agents — a dense totals line and its provenance @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/agents');
  // Scoped to the row, because the page's own lede explains the shell reader in
  // the same words the figure uses.
  await page.locator('.totals .via-shell').first().waitFor();
  await page.locator('.totals .maybe').first().waitFor();
  await expectCleanLayout(page, testInfo);
});

/**
 * The timeline is the densest ROW on the site — a minute, a session, a kind, a
 * repository, a machine, a fold count and a verdict — and its evidence panel
 * carries verbatim shell commands, which are the longest unbreakable strings
 * this app renders anywhere.
 */
test('timeline — seven facts on a row, and a turn opened @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/doing');

  // The shape of the WHOLE filtered range, which the rows cannot show.
  await page.getByText('769652 moments').waitFor();
  await page.locator('.moments > li').first().waitFor();
  // A session that was never named renders 36 characters of id.
  await page.getByText('6f7c2f11-0000-4000-8000-000000000002').waitFor();
  // What opening a row would show, BEFORE it is opened — including the 0.
  // Both branches on screen at once, or the empty one is never rendered here.
  await page.getByText('936 effects').waitFor();
  // Two of them now, and that is the assertion. A delegated turn has no
  // file effects either, so the empty branch has two shapes reaching it — and a
  // `.first()` here would pass just as well if one of them stopped rendering.
  await expect(page.getByText('no evidence')).toHaveCount(2);
  await expectCleanLayout(page, testInfo);

  // Wait for the ANSWER, not for the row. What this page draws while the
  // effects request is in flight is a progress bar, and asserting layout on it
  // would be measuring the pending state — the whole of memview#735 was two
  // checks that settled on their own race.
  await page.locator('.moments > li').first().locator('.row').click();
  await page.locator('.evidence .effects > li').first().waitFor();
  await page.getByText('quantiseLegCost.ts', { exact: false }).first().waitFor();

  // The WORD, never the wire's letter. The artefact renames every variant to
  // one character because it is read over a VPN; a page drawing that straight
  // said `w` and `s` at the reader.
  await page.getByText('wrote', { exact: true }).waitFor();
  await page.getByText('searched', { exact: true }).waitFor();

  // A locus is drawn as a PHRASE, and the negative is the real assertion
  //. Its `path` is the directory the subject sits in, so a
  // template printing it bare would say `/…/health/src` on a row whose command
  // is a `wc` — indistinguishable from having read the directory itself, and
  // claiming a name the reader deliberately refused to give.
  await page.getByText('located', { exact: true }).waitFor();
  await expect(page.getByText('a file in /Users/example/Code/health/src')).toHaveCount(1);
  await expect(page.getByText('/Users/example/Code/health/src', { exact: true })).toHaveCount(0);

  // The two things a summary would drop, and the reason this panel exists.
  //
  // Exactly one of the three, and the count is the point. This assertion
  // passed for years over a fixture holding a boolean the wire never sends, so
  // it proved the template works given a boolean rather than given an effect
  //. Counting pins which rows draw it, so a condition that fires
  // for all of them — or none — fails here rather than reading as fine.
  await expect(page.getByText('may not have run')).toHaveCount(1);
  await page.getByText('and 12 more this could not name a subject for').waitFor();

  await expectCleanLayout(page, testInfo);
});

test('search results — snippets under long slugs @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.goto('/search?q=lean');
  await page.getByText('BigInt quant twin', { exact: false }).waitFor();
  await expectCleanLayout(page, testInfo);
});

test('graph — cluster legend of long slugs under the canvas @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/graph');
  // Every reading of the size control, because each one re-renders the canvas
  // and any of them can be the one that throws on a memory with no usage.
  for (const label of ['edited', 'fresh', 'linked', 'used']) {
    await page.getByRole('button', { name: label, exact: true }).click();
  }
  // The legend names each cluster after its most-connected member, so what has
  // to fit is a full memory slug, not a hand-written section title.
  await page.getByRole('heading', { name: 'clusters' }).waitFor();
  await page.locator('.legend button').first().waitFor();
  await expectCleanLayout(page, testInfo);
});

/**
 * The trail scrolls sideways BY DESIGN. A walk of six memories is six
 * unbreakable snake_case slugs, which is wider than a phone at any font size,
 * and truncating the walk would throw away how the reader got where they are —
 * which is half of what a path through the corpus tells you.
 */
const TRAIL_SCROLLER = ['.trail ol'];

test('graph — a walk: trail crumbs and hop list @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  // Entered by URL, then walked by clicking a hop. Clicking the canvas instead
  // would mean picking a pixel, and which pixel a node lands on depends on where
  // the force layout happened to settle — that measures the simulation.
  await page.goto('/graph?walk=project_health_verified_core_lean_0');
  await page.getByText('one hop away').waitFor();
  await page.locator('.hops button').first().click();
  // Two crumbs now: the walk was extended, not replaced.
  await page.locator('.trail li').nth(1).waitFor();
  await expectCleanLayout(page, testInfo, { allow: TRAIL_SCROLLER });
});

test('graph — a linked walk survives a cold load @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.goto(
    '/graph?walk=project_health_verified_core_lean_0,project_health_verified_core_lean_3',
  );
  // Both crumbs, and the walk standing on the second one. The ordering this
  // pins is the whole risk: the URL is read before the corpus arrives, and a
  // walk checked against an empty graph drops every name it has and lands on
  // an unfocused picture with no sign the link ever said otherwise.
  await page.locator('.trail li').nth(1).waitFor();
  await page
    .getByRole('heading', { name: 'project_health_verified_core_lean_3', exact: true })
    .waitFor();
  await expectCleanLayout(page, testInfo, { allow: TRAIL_SCROLLER });
});

/**
 * The graph is painted on a canvas, which is the one place the stylesheet does
 * not reach: an unparseable colour assigned to `fillStyle` is ignored in
 * SILENCE, leaving the previous value (black on a fresh context). Nothing else
 * in this suite can see that — the layout checks measure geometry, the unit
 * tests never rasterise, and the page is perfectly valid. So this reads pixels.
 *
 * Both schemes, because the classic form of the bug (a Material token, which
 * computes to `light-dark(...)`) is invisible in light mode.
 */
for (const scheme of ['light', 'dark'] as const) {
  test(`graph canvas stays legible in ${scheme} mode`, async ({ page }, testInfo) => {
    await page.emulateMedia({ colorScheme: scheme });
    await mockApi(page);
    await page.goto('/graph');
    await page.locator('app-graph-view canvas').waitFor();
    // The force layout settles over a few frames; measure once it has drawn.
    await page.waitForTimeout(1200);
    await expectCanvasLegible(page, testInfo, 'app-graph-view canvas');
  });
}

// The failure states, which no other case reaches: every test above mocks a
// backend that answers. They are the states most likely to be wrong on a phone,
// because they are the ones nobody looks at — and a sentence plus a button is
// exactly the shape that wraps badly at 412px.
test('search — a failed search says so rather than "No matches." @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.route('**/api/search**', (r) => r.fulfill({ status: 500, body: 'boom' }));
  await page.goto('/search?q=lean');
  await page.getByText("The search didn't run", { exact: false }).waitFor();
  // The claim this replaces must be absent: rendering both would be worse than
  // rendering only the wrong one.
  await expect(page.locator('.empty')).toHaveCount(0);
  await expectCleanLayout(page, testInfo);
});

test('memory — a failed load is not "there is no memory" @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.route('**/api/memory/**', (r) => r.fulfill({ status: 500, body: 'boom' }));
  await page.goto('/m/project_health_verified_core_lean');
  await page.getByText("didn't load", { exact: false }).waitFor();
  await expect(page.getByText('There is no memory of this name')).toHaveCount(0);
  await expectCleanLayout(page, testInfo);
});

test('memory — a 404 says there is no such memory @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.route('**/api/memory/**', (r) => r.fulfill({ status: 404, body: 'no such memory' }));
  await page.goto('/m/project_never_written');
  await page.getByText('There is no memory of this name', { exact: false }).waitFor();
  await expectCleanLayout(page, testInfo);
});

test('reader — prose bar labels, deep paths and a `$( )` subject @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/reader');

  // Both headline figures, or the page is advertising. 99.2% understood
  // is the claim and 4.6% unnameable is its ceiling; a render that dropped the
  // second would still look correct in isolation, which is exactly why the
  // assertion names both.
  await page.getByText('99.2%').waitFor();
  await page.getByText('4.6%').waitFor();
  await page.getByText('of file uses name a subject the text cannot determine').waitFor();

  // The widest shape label in the real artefact, wrapping rather than spilling.
  await page.getByText('run a program on another machine (no shell)').waitFor();
  // The admission is IN the chart, not under it.
  await page.getByText('not understood').waitFor();

  // A path deeper than the viewport, and a subject that is a whole command
  // substitution — the two strings with no break opportunity in them.
  await page
    .getByText('/home/example/Code/memview/frontend/projects/console-web/e2e/ui-pages.spec.ts')
    .waitFor();
  await page.getByText('$(find InstantUpload -name "$f" | head -1)').waitFor();

  // The subtraction the page makes rather than the server: 63,642 unconfirmable.
  await page.getByText('63,642', { exact: false }).waitFor();

  // Tables are drawn as their own kind, and the page SAYS so. The figures
  // alone would read as a subset of the file counts above them, which is the
  // one misreading this whole separation exists to prevent.
  await page.getByText('tables, not files').waitFor();
  await page.getByText('2,747').waitFor();
  await page.getByText('151').first().waitFor();
  await page.getByText('location_equipment_option').waitFor();

  // The two lists that are NOT the worklist, and the page has to say which
  // is which. A call to a script's own function and a call named by a
  // variable are both counted and neither can ever be taught, so drawing them
  // as unread commands would put work on the queue that nobody can do.
  await page.getByText('a function the calling script declares itself', { exact: false }).waitFor();
  await page.getByText('is a variable nobody bound', { exact: false }).waitFor();
  await page.getByText('$ADB').waitFor();

  await expectIconFontLoaded(page);
  await expectCleanLayout(page, testInfo);
});

test('reader — an unmined artefact says so, rather than drawing zeroes @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  // 404, not an empty body. "Nothing has been mined" and "the survey found
  // nothing" are different claims, and a page that rendered 0.0% for the first
  // would be stating the second.
  await page.route('**/api/reading', (r) => r.fulfill({ status: 404, body: '' }));
  await page.goto('/reader');

  await page.getByText('No survey has been mined here').waitFor();
  await expect(page.getByText('0.0%')).toHaveCount(0);
  await expectCleanLayout(page, testInfo);
});
