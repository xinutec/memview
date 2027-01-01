import { expect, test, type Page } from '@playwright/test';
import { screens } from '@xinutec/ui-harness/routes';

import ROUTES from './routes.json';
import type {
  Card,
  Found,
  IndexPage,
  Me,
  MemoryPage,
  FrontPage,
  SessionPage,
  SubjectPage,
  WorkMatch,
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
      passage:
        '… proved bit-exact against the BigInt quant twin; the flip gate records accepted deltas rather than silently breaking golden <b>byte</b>-identity …',
    },
    {
      ...LAUNCHD,
      passage:
        'launchd on /Volumes/Backup: spawn exit 78; the child exec HANGS in dyld before <b>main</b> …',
    },
  ],
  found: 340,
  relaxed: true,
} satisfies Found;

/** Long names, a renamed file and another machine: the widest the evidence gets. */
const WORK = [
  {
    name: 'hardware',
    edits: 47029,
    reads: 197365,
    matching: 4413,
    files: [
      {
        path: 'health/src/geo/annotate-road-matches-against-the-walk-matcher.ts',
        was: ['health/src/geo/road-matches.ts'],
        edits: 3110,
        reads: 4820,
      },
      { path: '/etc/nixos/configuration.nix', host: 'odin', edits: 44, reads: 312 },
    ],
  },
  ...['health', 'memview', 'dev-lint', 'recall'].map((name) => ({
    name,
    edits: 1,
    reads: 1,
    matching: 1,
    files: [{ path: `${name}/main.rs`, edits: 1, reads: 1 }],
  })),
] satisfies WorkMatch[];

const SESSION = {
  name: 'hardware',
  works_in: ['xinutec-infra', 'nixos-config', 'dev-lint'],
  last: '2026-08-07T12:00:00Z',
  memories: CARDS,
} satisfies SessionPage;

async function mockApi(page: Page): Promise<void> {
  await page.route('**/api/**', (r) => r.fulfill({ status: 204, body: '' }));
  await page.route('**/api/me', (r) => r.fulfill({ json: ME }));
  await page.route('**/api/index', (r) => r.fulfill({ json: INDEX }));
  await page.route('**/api/overview', (r) => r.fulfill({ json: OVERVIEW }));
  await page.route('**/api/subject/**', (r) => r.fulfill({ json: SUBJECT }));
  await page.route('**/api/memory/**', (r) => r.fulfill({ json: MEMORY_PAGE }));
  await page.route('**/api/search**', (r) => r.fulfill({ json: SEARCH }));
  await page.route('**/api/session/**', (r) => r.fulfill({ json: SESSION }));
  await page.route('**/api/work**', (r) => r.fulfill({ json: WORK }));
}

/** Intended horizontal scrollers, by route, for the every-route check below. */
const SCROLLERS: Readonly<Record<string, string[]>> = {
  '/m/:name': ['.md-content pre', '.md-content table'],
};

/** Every screen in the route table (`routes.json`), not only those a test above opens. */
for (const { route, url } of screens(ROUTES.routes, {
  name: 'project_health_verified_core_lean',
  subject: 'health',
  session: 'hardware',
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

test('session page — what it reads, and from a name that leads there @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/m/project_health_verified_core_lean');
  await page.getByRole('link', { name: 'health 321' }).click();
  await page.waitForURL('**/by/health');
  await page.getByText('Most about health, mac and code.').waitFor();
  await expectUpInTheBar(page);
  await expectCleanLayout(page, testInfo);
});

test('search results — passages under long titles, and who works on it @ phone width', async ({
  page,
}, testInfo) => {
  await mockApi(page);
  await page.goto('/search?q=lean');
  await page.getByText('BigInt quant twin', { exact: false }).waitFor();
  await expectCleanLayout(page, testInfo);
  await page.getByText('Who works on this: hardware, health, memview and 2 more').click();
  await page.getByText('annotate-road-matches', { exact: false }).waitFor();
  await expectCleanLayout(page, testInfo);
});

/** A list stays beside a memory opened from it, where by itself the memory has the
 *  list of its subject. */
test('results and what a session reads stay beside a memory opened from them', async ({
  page,
}, testInfo) => {
  await page.setViewportSize({ width: 1440, height: 900 });
  await mockApi(page);
  await page.goto('/');
  await page.getByPlaceholder('Search what is known').fill('lean');
  await page.keyboard.press('Enter');
  await page.locator('app-search-view app-memory-row a').first().click();
  await page.getByRole('heading', { name: MEMORY_PAGE.title }).waitFor();
  await expect(page.locator('app-search-view [aria-current]')).toHaveCount(1);
  await expect(page.getByPlaceholder('Search what is known')).toHaveCount(1);
  await expectCleanLayout(page, testInfo, { allow: MD_SCROLLERS });
  await page.locator('app-memory-view').getByRole('link', { name: 'health 321' }).click();
  await page.locator('app-session-view app-memory-row a').first().click();
  await expect(page.locator('app-session-view [aria-current]')).toHaveCount(1);
  await expect(page.locator('app-subject-view')).toHaveCount(0);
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
