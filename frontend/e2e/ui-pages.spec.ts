import { expect, test, type Page } from '@playwright/test';
import { screens } from '@xinutec/ui-harness/routes';

import ROUTES from './routes.json';
import type {
  AgentsResult,
  Card,
  CorpusRead,
  Evidence,
  Found,
  IndexPage,
  Me,
  MemoryPage,
  FrontPage,
  SubjectPage,
  Timeline,
} from '../src/app/models';
// The fleet-shared harness, published as @xinutec/ui-harness (source repo
// ~/Code/ui-harness). Ships compiled JS, so it loads straight from node_modules.
import {
  expectBackGoesUp,
  expectIconFontLoaded,
  expectCleanLayout,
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

/** One memory of each type. These are real rows, as the layout is only stressed
 *  honestly by real title lengths and descriptions. Keep them to the *technical* end
 *  of the corpus: this file is committed, and a row about the person rather than the
 *  work has no business travelling with the source. */
const LEAN = {
  name: 'project_health_verified_core_lean',
  title: 'Verified core Lean',
  description: 'Lean 4 port of the health matcher — bit-exact against the TypeScript quant twin',
  subject: 'health',
  mtype: 'project',
  reads: 412,
  created: '2026-06-01T09:00:00Z',
} satisfies Card;
const LAUNCHD = {
  name: 'reference_launchd_tcc_external_volume',
  title: 'launchd on an external volume',
  description:
    'launchd jobs on <code>/Volumes/Backup</code> die with spawn exit 78; the child exec HANGS in dyld',
  subject: 'mac',
  mtype: 'reference',
  reads: 96,
  created: '2026-06-01T09:00:00Z',
} satisfies Card;
const MAGIC = {
  name: 'feedback_no_magic_strings_use_upstream_taxonomy',
  title: "No magic strings: use the upstream project's taxonomy",
  description:
    "Don't hard-code a magic string from another service; use/extend its taxonomy at the source",
  subject: 'code',
  mtype: 'feedback',
  reads: 7,
  created: '2026-06-01T09:00:00Z',
} satisfies Card;
const CYCLING = {
  name: 'user_cycling',
  title: 'Cycling',
  description: '"cycling" from the classifier is a misclassification',
  subject: 'health',
  mtype: 'user',
  reads: 1,
  created: '2026-06-01T09:00:00Z',
} satisfies Card;
const CARDS = [LEAN, LAUNCHD, MAGIC, CYCLING];

/** A memory page with everything that can crowd the column: a long title,
 *  a long description, prose with inline code, a fenced block, a table, and
 *  connections over several subjects. */
const MEMORY_PAGE = {
  ...LEAN,
  title: 'A startup migration longer than the liveness probe restarts the pod',
  modified: '2026-07-20T09:00:00Z',
  written_by: 'health',
  readers: [
    { session: 'health', reads: 321 },
    { session: '6f7c2f11-0000-4000-8000-000000000002', reads: 60 },
    { session: 'memview', reads: 31 },
  ],
  near: CARDS,
  written:
    'health verified core in Lean 4 — V1–V4 shipped; read <code>docs/verified-core.md</code> FIRST',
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

/** As many subjects as the real corpus has, of its sizes, under short plain words. */
const SUBJECTS = [
  ...[80, 69, 37, 28, 28, 26, 21, 18, 15, 12, 10, 9, 8, 5, 5, 4, 2, 1, 1].map((n) => [
    'project',
    n,
  ]),
  ...[65, 24, 23, 20, 20, 20, 19, 16, 15].map((n) => ['work', n]),
  ...[35, 31, 24, 21, 20, 16, 14, 13, 10].map((n) => ['tools', n]),
  ...[30, 9].map((n) => ['you', n]),
].map(([kind, memories], i) => ({
  name: i === 0 ? 'health' : `${['rain', 'harbour', 'hill', 'lighthouse', 'boats'][i % 5]}${i}`,
  kind: String(kind),
  about: 'What is known about it.',
  memories: Number(memories),
}));

const OVERVIEW = {
  memories: 824,
  subjects: SUBJECTS,
  ties: SUBJECTS.slice(1).map((s, i) => ({
    a: SUBJECTS[i]?.name ?? '',
    b: s.name,
    links: 3 + i,
    closest: i % 3 !== 0,
  })),
  readers: MEMORY_PAGE.readers,
  latest: CARDS,
  counted: '2026-08-07T12:00:00Z',
} satisfies FrontPage;

const SEARCH = {
  hits: [
    {
      ...LEAN,
      snippet:
        '…proved bit-exact against the BigInt quant twin; the flip gate records accepted deltas rather than silently breaking golden byte-identity…',
    },
    {
      ...LAUNCHD,
      snippet:
        '…launchd + /Volumes/Backup: spawn exit 78; the child exec HANGS in dyld before main…',
    },
  ],
  relaxed: false,
} satisfies Found;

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
  await page.route('**/api/overview', (r) => r.fulfill({ json: OVERVIEW }));
  await page.route('**/api/subject/**', (r) => r.fulfill({ json: SUBJECT }));
  await page.route('**/api/memory/**', (r) => r.fulfill({ json: MEMORY_PAGE }));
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
  await expectRecoversFromMissingBundle(page, '/', 'text=Learned lately');
});

test('front page — every subject on the map, a name on each @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/');
  const map = page.locator('app-subject-map');
  await expect(map.getByRole('link')).toHaveCount(SUBJECTS.length);
  await expect(map.locator('li')).toHaveText([
    'projects',
    'how we work',
    'how tools behave',
    'you',
  ]);
  await expect(page.locator('app-memory-row')).toHaveCount(CARDS.length);
  await expectIconFontLoaded(page);
  await expectCleanLayout(page, testInfo);
  await map.getByRole('link', { name: 'health, 80 memories' }).click();
  await page.waitForURL('**/s/health');
});

test('front page — a search goes to its results @ phone width', async ({ page }) => {
  await mockApi(page);
  await page.goto('/');
  await page.getByPlaceholder('Search what is known').fill('lean');
  await page.keyboard.press('Enter');
  await page.waitForURL('**/search?q=lean');
  await page.getByText('BigInt quant twin', { exact: false }).waitFor();
});

/** A list is read down and gone back to: a phone that opens it again at its top
 *  loses the reader's place every time they look at one memory. */
test('a list is where it was left when a memory is closed @ phone width', async ({ page }) => {
  await mockApi(page);
  await page.route('**/api/subject/**', (r) =>
    r.fulfill({
      json: {
        ...SUBJECT,
        memories: Array.from({ length: 9 }, (_, i) => ({ ...LEAN, name: `project_${i}` })),
      } satisfies SubjectPage,
    }),
  );
  await page.goto('/s/health');
  const list = page.locator('app-subject-view');
  await page.locator('app-memory-row').nth(8).waitFor();
  await list.evaluate((el) => (el.scrollTop = 200));
  await page.locator('app-memory-row a').nth(5).click();
  await page.getByRole('heading', { name: MEMORY_PAGE.title }).waitFor();
  await expect(list).toBeHidden();
  await page.goBack();
  await expect(list).toBeVisible();
  await expect.poll(() => list.evaluate((el) => el.scrollTop)).toBe(200);
});

/** What fits stands side by side; nothing scrolls sideways at any of the widths. */
for (const { width, height, memory, front } of [
  { width: 820, height: 1180, memory: ['app-subject-view', 'app-memory-view'], front: 1 },
  {
    width: 1440,
    height: 900,
    memory: ['app-home-view', 'app-subject-view', 'app-memory-view'],
    front: 1,
  },
]) {
  test(`columns — as many as fit ${width} pixels`, async ({ page }, testInfo) => {
    await page.setViewportSize({ width, height });
    await mockApi(page);
    await page.goto('/m/project_health_verified_core_lean');
    const columns = page.locator('app-library > :visible');
    await expect(columns).toHaveCount(memory.length);
    for (const column of memory) await expect(page.locator(column)).toBeVisible();
    // The memory on view is marked in its subject's list.
    await expect(page.locator('app-subject-view [aria-current]')).toHaveCount(1);
    await expectCleanLayout(page, testInfo, { allow: MD_SCROLLERS });
    await page.goto('/');
    await page.getByText('Who reads most').waitFor();
    await expect(columns).toHaveCount(front);
    await expectCleanLayout(page, testInfo);
  });
}

test('what a session starts with — dense link runs lay out cleanly @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/index');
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

test('search results — passages under long titles @ phone width', async ({ page }, testInfo) => {
  await mockApi(page);
  await page.goto('/search?q=lean');
  await page.getByText('BigInt quant twin', { exact: false }).waitFor();
  await expectCleanLayout(page, testInfo);
});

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

test('front page — a server that does not answer is not an empty memory @ phone width', async ({
  page,
}) => {
  await mockApi(page);
  await page.route('**/api/overview', (r) => r.fulfill({ status: 502, body: '' }));
  await page.goto('/');
  await page.getByText("This didn't load").waitFor();
  await expect(page.locator('app-subject-map')).toHaveCount(0);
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
