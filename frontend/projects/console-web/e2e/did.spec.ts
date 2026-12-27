import {
  BUSY_BAR,
  NEXT,
  RUNNING,
  STATE,
  expect,
  expectCleanLayout,
  expectNoClippedText,
  expectThumbTargets,
  expectUpInTheBar,
  mockRunner,
  routeStream,
  test,
  type Done,
  type Earlier,
  type Overview,
  type Page,
  type Timed,
  type Told,
} from './console';

test.use({ serviceWorkers: 'block' });

const AT = 2165295411;
const HOME = '/home/example/Code';

const EDIT = 'python3 fix.py && nix develop -c cargo test -p console-tui 2>&1 | tail -20';
const AGAIN = 'nix develop -c cargo test -p console-tui 2>&1 | tail -20 && git push -q';

/** An instruction with every kind of row, and the words that are hardest to fit. */
const DID = {
  at: AT,
  message: 'm1',
  said: 'Make the text UI easier to read, and push it once the tests pass',
  latest: true,
  from: NEXT,
  to: NEXT + 80 * 60_000,
  calls: 62,
  failed: 4,
  running: 0,
  changed: [
    {
      path: `${HOME}/memview/console/tui/src/markdown.rs`,
      repo: 'memview',
      within: 'console/tui/src/markdown.rs',
      added: 114,
      removed: 52,
      calls: ['c1'],
    },
    {
      path: `${HOME}/memview/console/tui/src/lines.rs`,
      repo: 'memview',
      within: 'console/tui/src/lines.rs',
      added: 37,
      removed: 17,
      calls: ['c1'],
    },
    {
      path: `${HOME}/memview/docs/agent-console.md`,
      repo: 'memview',
      within: 'docs/agent-console.md',
      added: 4,
      removed: 0,
      calls: ['c1'],
    },
    {
      path: `${HOME}/memview/gate.json`,
      repo: 'memview',
      within: 'gate.json',
      added: 13,
      removed: 0,
      calls: [],
    },
    {
      path: `${HOME}/kubes/dhall/a-directory-with-a-long-name-for-a-phone/networkpolicy.yaml`,
      repo: 'kubes',
      within: 'dhall/a-directory-with-a-long-name-for-a-phone/networkpolicy.yaml',
      added: 0,
      removed: 9,
      calls: ['c2'],
    },
    { path: '/home/example/scratch/fix.py', added: 43, removed: 0, calls: ['c1'] },
  ],
  checked: [
    {
      name: 'tests of console-tui',
      repo: 'memview',
      gated: false,
      runs: [
        { call: 'c1', ok: false, says: '1 failed, 67 passed' },
        { call: 'c2', ok: true, says: '69 passed' },
      ],
    },
    { name: 'clippy', repo: 'memview', gated: false, runs: [{ call: 'c1' }] },
    {
      name: 'commit gate',
      repo: 'memview',
      gated: false,
      runs: [{ call: 'c2', ok: false, says: '1 of 26 checks failed' }],
    },
  ],
  commits: [
    {
      sha: '0ec1697',
      subject:
        'console-tui: what was said stands out from what was run, and prose keeps to ninety columns',
      repo: 'memview',
      files: 12,
      call: 'c2',
    },
  ],
  outside: [
    { did: 'Pushed', on: ['memview'], calls: ['c2'], failed: 0 },
    { did: 'Edited task', on: ['#1364', '#2098'], calls: ['c1', 'c2'], failed: 0 },
    {
      did: 'Restarted',
      on: ['health', 'recall', 'home', 'life', 'music'],
      at: 'on isis',
      calls: ['c1', 'c1', 'c1', 'c2', 'c2'],
      failed: 0,
    },
    { did: 'Tapped the screen', on: [], at: 'on 10.0.0.9', calls: ['c1', 'c1', 'c2'], failed: 1 },
  ],
} satisfies Done;

const TOLD = {
  did: {
    ...DID,
    changed: DID.changed.map((file, at) =>
      at
        ? file
        : {
            ...file,
            hunks: [
              { path: file.path, before: 'fn wide() {}\n', after: 'const READING: usize = 90;\n' },
            ],
          },
    ),
  },
  events: [
    {
      kind: 'tool',
      id: 'c1',
      name: 'Bash',
      does: { kind: 'bash', command: EDIT, description: 'Lay the prose out at ninety columns' },
      at: NEXT,
    },
    {
      kind: 'tool_result',
      id: 'c1',
      ok: false,
      detail: 'test result: FAILED. 67 passed; 1 failed',
      at: NEXT,
    },
    {
      kind: 'tool',
      id: 'c2',
      name: 'Bash',
      does: {
        kind: 'bash',
        command: AGAIN,
        description: 'Fix the wrapped heading, then test and push',
      },
      at: NEXT,
    },
    {
      kind: 'tool_result',
      id: 'c2',
      ok: true,
      detail: 'test result: ok. 69 passed; 0 failed',
      at: NEXT,
    },
  ],
} satisfies Told;

/** What was done for a message further back than the screen begins, as [DID] says. */
const EARLIER = {
  ...DID,
  at: 40,
  message: 'm0',
  changed: DID.changed.slice(0, 1),
  checked: [],
  outside: [],
} satisfies Done;

/** A session at whose end the work for one message ends, and that [DID] tells of. */
async function mockDid(page: Page): Promise<void> {
  await mockRunner(page);
  await page.route('**/api/sessions/*/did?**', (r) =>
    r.fulfill({ json: [EARLIER, DID] satisfies Done[] }),
  );
  await page.route(`**/api/sessions/*/did/${AT}`, (r) => r.fulfill({ json: DID satisfies Done }));
  // Its key is a path, slashes and all.
  await page.route(`**/api/sessions/*/did/${AT}/**`, (r) =>
    r.fulfill({ json: TOLD satisfies Told }),
  );
  await page.route('**/api/sessions/*/earlier*', (r) =>
    r.fulfill({ json: { events: [], from: 0 } satisfies Earlier }),
  );
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body:
        (
          [
            { kind: 'started', model: 'claude-opus-5[1m]', cwd: HOME, tools: 14 },
            { kind: 'joined', earlier: 1, from: 60, restarted: false, at: NEXT },
            { kind: 'text', text: 'And that is the end of it.', at: NEXT },
            { kind: 'prompt', text: DID.said, id: DID.message, at: NEXT },
            { kind: 'text', text: 'Both are in, and pushed.', at: NEXT },
            { kind: 'prompt', text: 'Thanks', id: 'm2', at: NEXT },
          ] satisfies Timed[]
        )
          .map((event) => `data: ${JSON.stringify(event)}\n\n`)
          .join('') + 'event: caught-up\ndata: {}\n\n',
    }),
  );
}

test('a message says what was done for it, and opens the page of it @ phone width', async ({
  page,
}, testInfo) => {
  await mockDid(page);
  await page.goto(`/s/${RUNNING.id}`);
  // Where the work on each ends, above the next message; also for the one said
  // before the screen begins, and under no message nothing was done for.
  const rows = page.locator('app-session-view .transcript > li:not(.earlier)');
  await expect(rows).toContainText([
    'read from the transcript',
    'And that is the end of it.',
    '1 file · committed',
    DID.said,
    'Both are in, and pushed.',
    '5 files · 1 check passing, 1 failing · committed, pushed memview, edited task #1364 and #2098, 2 more',
    'Thanks',
  ]);
  const done = page.locator('.entry.done').last();
  await expectNoClippedText(page, testInfo, '.entry.done');
  await expectCleanLayout(page, testInfo, { allow: BUSY_BAR });
  await expectThumbTargets(page);

  await done.getByRole('link').click();
  const view = page.locator('app-did-view');
  await expect(view.locator('.lede')).toContainText('62 calls · 4 failed');
  await expect(view.locator('.changed .tally')).toContainText('5 files');
  // Five of a part, then the rest when asked for.
  await expect(view.locator('.changed .row')).toHaveCount(6);
  await view.locator('.changed').getByRole('button', { name: '1 more' }).click();
  await expect(view.locator('.changed .name')).toHaveText([
    'markdown.rs',
    'lines.rs',
    'agent-console.md',
    'gate.json',
    'networkpolicy.yaml',
    'fix.py',
  ]);
  // Known from the commit alone, and said so rather than passed over.
  await expect(view.locator('.changed .row').nth(3)).toContainText('a step it could not follow');
  // What stands failed is first, and a check nobody could read claims nothing.
  await expect(view.locator('.checked .row')).toContainText([
    '1 of 26 checks failed',
    '69 passed, after 1 failed',
    'result not read',
  ]);
  await expect(view.locator('.outside .row').first()).toContainText('0ec1697 · memview · 12 files');
  await expect(view.locator('.outside .name').nth(3)).toHaveText(
    'Restarted health, recall, home, life and 1 more on isis',
  );
  await expect(view.locator('.outside .row').last()).toContainText('2 times, 1 try failed');
  await expectCleanLayout(page, testInfo);
  await expectNoClippedText(page, testInfo, 'app-did-view');
  await expectThumbTargets(page);
  await expectUpInTheBar(page);
});

test('a file and a check open on the calls behind them @ phone width', async ({
  page,
}, testInfo) => {
  await mockDid(page);
  await page.goto(`/s/${RUNNING.id}/did/${AT}`);
  const view = page.locator('app-did-view');
  const part = page.locator('app-did-part-view');

  await view.locator('.changed .row').first().click();
  await expect(part.locator('h2')).toHaveText('markdown.rs');
  await expect(part.locator('.about')).toContainText('+114 −52 in 1 call');
  await expect(part.locator('.line.added')).toHaveText('+ const READING: usize = 90;');
  await expect(part.locator('.entry')).toContainText('Lay the prose out at ninety columns');
  await expectCleanLayout(page, testInfo);
  await expectUpInTheBar(page);
  await page.goBack();

  // Every run, with what it answered; and a call opens as any other does, over
  // the runs, so the next one is a tap away.
  await view.locator('.checked .row').nth(1).click();
  await expect(part.locator('.said')).toHaveText(['1 failed, 67 passed', '69 passed']);
  await expectThumbTargets(page);
  const sheet = page.locator('app-command-sheet');
  await part.locator('.entry button.opens').last().click();
  await expect(sheet.locator('.raw')).toHaveText(AGAIN);
  await page.goBack();
  await expect(sheet).toHaveCount(0);
  await part.locator('.entry button.opens').first().click();
  await expect(sheet.locator('.raw')).toHaveText(EDIT);
  await page.goBack();
  await expect(sheet).toHaveCount(0);
  await page.goBack();
  await expect(view.locator('.checked .row')).toHaveCount(3);

  // An act is known by what was done and where.
  await view.locator('.outside .row').nth(3).click();
  await expect(part.locator('h2')).toHaveText('Restarted on isis');
  await expect(part.locator('.about')).toHaveText('health, recall, home, life, music');
  await expect(part.locator('.entry')).toHaveCount(2);
});

test('the page keeps up while the session is at work on it @ phone width', async ({ page }) => {
  await mockDid(page);
  const working = { ...STATE, sessions: [{ ...RUNNING, working: true }] } satisfies Overview;
  await page.route('**/api/state', (r) => r.fulfill({ json: working }));
  let asked = 0;
  await page.route(`**/api/sessions/*/did/${AT}`, (r) => {
    asked += 1;
    const over = asked > 1;
    const did = { ...DID, latest: !over, running: over ? 0 : 1, calls: over ? 63 : 62 };
    return r.fulfill({ json: did satisfies Done });
  });
  await page.goto(`/s/${RUNNING.id}/did/${AT}`);
  const lede = page.locator('app-did-view .lede');
  await expect(lede).toContainText('62 calls · 4 failed · 1 running');
  await expect(lede).toContainText('63 calls · 4 failed');
  // A message came after it, so nothing more will be done for it: once more to be
  // sure, and no further.
  await expect.poll(() => asked).toBe(3);
  await page.waitForTimeout(3500);
  expect(asked).toBe(3);
});
