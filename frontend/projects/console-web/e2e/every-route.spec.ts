import type { Page } from '@playwright/test';
import { expectBackGoesUp } from '@xinutec/ui-harness';
import { screens } from '@xinutec/ui-harness/routes';

import ROUTES from './routes.json';
import {
  NEXT,
  RUNNING,
  expect,
  expectCleanLayout,
  mockRunner,
  test,
  type Done,
  type Run,
  type Stretched,
  type Told,
} from './console';

test.use({ serviceWorkers: 'block' });

/** One workflow run with an agent in it, so its two screens have something to draw. */
const RUN = 'wf-sample';
const AGENT = 'a1';
/** Where the message begins that something was done for. */
const AT = '4096';

const DONE = {
  at: Number(AT),
  message: 'm1',
  said: 'Go ahead',
  latest: false,
  calls: 1,
  failed: 0,
  running: 0,
  changed: [],
  checked: [{ name: 'clippy', runs: [{ call: 'c1', ok: true }], gated: false }],
  commits: [],
  outside: [],
} satisfies Done;

/** What a route needs beside its path: which row of what was done. */
const QUERY: Readonly<Record<string, string>> = { '/s/:id/did/:at/:part': '?key=:clippy' };

/** The runner, with the sample run and its agent answering, and what a message came to. */
async function mockRun(page: Page): Promise<void> {
  await mockRunner(page);
  await page.route(`**/api/sessions/*/did/${AT}`, (r) => r.fulfill({ json: DONE satisfies Done }));
  await page.route(`**/api/sessions/*/did/${AT}/**`, (r) =>
    r.fulfill({ json: { did: DONE, events: [] } satisfies Told }),
  );
  await page.route(`**/api/sessions/*/workflows/${RUN}`, (r) =>
    r.fulfill({
      json: {
        phases: [{ title: 'Rewrite', agents: [{ id: AGENT, label: 'comments:core', done: true }] }],
      } satisfies Run,
    }),
  );
  await page.route(`**/api/sessions/*/workflows/${RUN}/agents/${AGENT}*`, (r) =>
    r.fulfill({
      // A read past the end finds nothing new, as the runner's does.
      json: new URL(r.request().url()).searchParams.has('after')
        ? ({ events: [], from: 100, to: 100 } satisfies Stretched)
        : ({
            events: [{ kind: 'text', text: 'Reading the runner first.', at: NEXT }],
            from: 0,
            to: 100,
          } satisfies Stretched),
    }),
  );
}

/** Every screen the console routes to, from its route table (`routes.json`). */
for (const { route, url: path } of screens(ROUTES.routes, {
  id: RUNNING.id,
  at: AT,
  part: 'checked',
  run: RUN,
  agent: AGENT,
})) {
  const url = path + (QUERY[route] ?? '');
  test(`back from ${route} as the first screen goes up`, async ({ page }) => {
    await mockRun(page);
    await expectBackGoesUp(page, url);
  });
  test(`${route} lays out cleanly @ phone width`, async ({ page }, testInfo) => {
    await mockRun(page);
    await page.goto(url);
    await expect(page.locator('ui-scaffold h1')).not.toBeEmpty();
    await expectCleanLayout(page, testInfo);
  });
}
