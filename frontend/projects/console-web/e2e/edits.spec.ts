import {
  BUSY_BAR,
  NEXT,
  RUNNING,
  SHEET,
  STATE,
  expect,
  expectCleanLayout,
  expectNoClippedText,
  expectUpInTheBar,
  mockRunner,
  openShell,
  openTools,
  routeStream,
  settleTransforms,
  test,
  type Call,
  type Overview,
  type Part,
  type Phrase,
  type Printed,
  type Run,
  type Stretched,
  type Timed,
} from './console';

test.use({ serviceWorkers: 'block' });

test('a command is told in steps, each opening on itself @ phone width', async ({
  page,
}, testInfo) => {
  // Paths and output are the widest strings there are, and an opened step has a rule down
  // their side: this is where they would push it sideways.
  const path =
    '/home/example/Code/health/lean/.lake/build/lib/Verified/Geo/WalkAnnotate.olean.private';
  const told = (role: Phrase['role'], ...words: string[]): Phrase => ({
    words: words.map((text, at) => ({ text, code: at % 2 === 1 })),
    role,
    reads: false,
  });
  const whole = { more: 0, sure: true };
  const parts: Part[] = [
    {
      by: [
        { command: 'cd ~/Code/health', silent: true, phrase: told('place', 'in ~/Code/health') },
      ],
      lines: [],
      ...whole,
    },
    {
      by: [{ command: 'echo "== the gate"', silent: false, phrase: told('heading') }],
      lines: ['== the gate'],
      ...whole,
    },
    {
      by: [
        {
          command: `ls -l ${path}`,
          silent: false,
          host: 'isis',
          phrase: told('asks', 'List ', 'WalkAnnotate.olean.private'),
        },
      ],
      lines: [`-rw-r--r-- 1 example staff 183224 Dec 24 20:43 ${path}`],
      ...whole,
    },
    {
      by: [
        {
          command: "python3 - <<'E'",
          silent: false,
          given: Array.from({ length: 30 }, (_, at) => `print(${at})`).join('\n'),
          phrase: told('asks', 'Run a Python program'),
        },
        {
          command: 'nix develop -c lake build',
          silent: false,
          phrase: told('asks', 'Run ', 'lake build'),
        },
      ],
      lines: Array.from({ length: 40 }, (_, at) => `[${at}/40] Built Verified.Geo`),
      more: 0,
      sure: false,
    },
  ];
  await mockRunner(page);
  const asked: string[] = [];
  await page.route('**/api/sessions/*/printed/*', (r) => {
    asked.push(new URL(r.request().url()).pathname);
    return r.fulfill({ json: { parts, running: true, gone: false, edits: [] } satisfies Printed });
  });
  await page.goto(`/s/${RUNNING.id}`);
  await openTools(page);
  await page.getByRole('button', { name: /verified_cli/ }).click();

  const sheet = page.locator(SHEET);
  const steps = sheet.locator('app-steps details');
  await expect(steps).toHaveCount(2);
  await settleTransforms(page);
  await expect(sheet.locator('app-steps > .heading')).toHaveText('the gate');
  await expect(sheet.locator('app-steps .place')).toHaveText([
    'in ~/Code/health',
    'on isis',
    'on this machine again',
  ]);
  await expect(steps.last().locator('.result')).toHaveText('40 lines');
  await expect(steps.last().locator('.preview.likely')).toContainText('[3/40]');
  await expect(sheet.locator('app-steps > .note')).toContainText('Still running');
  expect(asked).toHaveLength(1);
  expect(asked[0]).toMatch(new RegExp(`/api/sessions/${RUNNING.id}/printed/toolu_`));
  await expectCleanLayout(page, testInfo, { root: SHEET });

  const row = steps.last().locator('summary');
  expect((await row.boundingBox())?.height).toBeGreaterThanOrEqual(48);
  await row.click();
  await expect(steps.last().locator('.preview')).toBeHidden();
  await expect(steps.last().locator('.command')).toHaveText([
    "python3 - <<'E'",
    'nix develop -c lake build',
  ]);
  await expectCleanLayout(page, testInfo, { root: SHEET });
  const more = steps.last().getByRole('button', { name: '18 more lines of it' });
  expect((await more.boundingBox())?.height).toBeGreaterThanOrEqual(48);
  await more.click();
  await expect(steps.last().locator('.given')).toContainText('print(29)');
  await expect(steps.last().locator('.lines')).toContainText('[39/40]');

  // All of the shell code, behind one button.
  await expect(sheet.locator('.raw')).toHaveCount(0);
  await sheet.getByRole('button', { name: 'Show the shell code' }).click();
  await expect(sheet.locator('.raw')).toContainText('nix develop -c lake build');
  await expect(sheet.locator('app-command-sheet > app-printed .prompt')).toHaveCount(4);
  await expectCleanLayout(page, testInfo, { root: SHEET });
});

test('a command that has no steps to tell is drawn as it is @ phone width', async ({ page }) => {
  await mockRunner(page);
  await page.route('**/api/sessions/*/printed/*', (r) =>
    r.fulfill({
      json: {
        parts: [{ by: [], lines: ['zsh: parse error near `}`'], more: 0, sure: true }],
        running: false,
        gone: false,
        edits: [],
      } satisfies Printed,
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);
  await openShell(page);
  await expect(page.locator('app-command-sheet .lines')).toHaveText('zsh: parse error near `}`');
  await expect(page.locator('.raw')).toContainText('nix develop -c lake build');
  await expect(page.locator('app-steps')).toHaveCount(0);
  await expect(page.locator('app-command-sheet button')).toHaveCount(0);
});

test('a command whose output cannot be read says so @ phone width', async ({ page }) => {
  await mockRunner(page);
  await page.route('**/api/sessions/*/printed/*', (r) =>
    r.fulfill({ status: 404, body: 'no result of toolu_1 on disk' }),
  );
  await page.goto(`/s/${RUNNING.id}`);
  await openShell(page);
  await expect(page.locator(`${SHEET} .note`).first()).toContainText('could not be read');
  await expect(page.locator('.raw')).toContainText('nix develop -c lake build');
});

test('an edit opens as a diff of what it replaced @ phone width', async ({ page }, testInfo) => {
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          {
            kind: 'tool',
            id: 'e1',
            name: 'Edit',
            does: {
              kind: 'edit',
              path: '/home/example/Code/xinutec-infra/plan/core/src/intent.rs',
              before:
                "/// Only this fact's probes are dropped, on the assumption that an effect closing one\n/// fact does not disturb another.\nfn dropped() {}",
              after: "/// Only this fact's probes are dropped.\nfn dropped() {}",
              everywhere: false,
            },
            at: NEXT,
          },
          {
            kind: 'tool_result',
            id: 'e1',
            ok: true,
            detail: 'The file has been updated.',
            at: NEXT,
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  await page.locator('.entry.tool button.opens').click();
  const sheet = page.locator('app-diff-sheet');
  await sheet.waitFor();
  await settleTransforms(page);
  await expect(sheet.locator('.who')).toHaveText('intent.rs');
  await expect(sheet.locator('.line.gone')).toHaveCount(2);
  await expect(sheet.locator('.line.added')).toHaveCount(1);
  await expect(sheet.locator('.line.same')).toContainText('fn dropped() {}');

  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
  await expectNoClippedText(page, testInfo, 'app-diff-sheet');
});

test('what a command is predicted to change is marked on its row and drawn in its sheet @ phone width', async ({
  page,
}, testInfo) => {
  const command = "sed -i '' 's/one/two/' src/a.rs";
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          { kind: 'tool', id: 'b1', name: 'Bash', does: { kind: 'bash', command }, at: NEXT },
          { kind: 'tool_result', id: 'b1', ok: true, detail: '', at: NEXT },
          {
            kind: 'edited',
            call: 'b1',
            hunks: [
              {
                path: '/home/example/Code/memview/src/a.rs',
                before: 'x\none\ny\n',
                after: 'x\ntwo\ny\n',
              },
            ],
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  const row = page.locator('.entry.tool');
  await expect(row.locator('mat-icon.edited')).toBeVisible();
  await row.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await sheet.locator('app-diff').waitFor();
  await settleTransforms(page);
  await expect(sheet.locator('.file')).toContainText('a.rs');
  await expect(sheet.locator('.line.gone')).toHaveText('− one');
  await expect(sheet.locator('.line.added')).toHaveText('+ two');
  await expect(sheet.locator('.line.same')).toHaveCount(2);
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('a command waiting for permission shows what it will change @ phone width', async ({
  page,
}, testInfo) => {
  const command = "cat > notes.txt <<'EOF'\nnew\nEOF";
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          { kind: 'tool', id: 'b1', name: 'Bash', does: { kind: 'bash', command }, at: NEXT },
          {
            kind: 'edited',
            call: 'b1',
            hunks: [{ path: '/home/example/Code/notes.txt', before: 'old\n', after: 'new\n' }],
          },
          {
            kind: 'ask',
            id: 'q1',
            call: 'b1',
            tool: 'Bash',
            does: { kind: 'bash', command },
            at: NEXT,
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  const card = page.locator('app-ask-card');
  await expect(card.getByRole('button', { name: 'allow' })).toBeVisible();
  await card.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.locator('.line.gone')).toHaveText('− old');
  await expect(sheet.locator('.line.added')).toHaveText('+ new');
  await settleTransforms(page);
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('a command is titled by its sentence, and asked about whole @ phone width', async ({
  page,
}, testInfo) => {
  const ran = 'git -C /home/example/Code/memview log --oneline -20 | grep -c console';
  const asked =
    'ssh root@isis.xinutec.org "kubectl -n health rollout restart deployment/health-sync" && ssh root@isis.xinutec.org "kubectl -n health rollout status deployment/health-sync --timeout=300s"';
  const says = 'Count the recent commits that touch the console and compare them with last week';
  const wants = 'Restart the health service and wait until it is up';
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          {
            kind: 'tool',
            id: 'b1',
            name: 'Bash',
            does: { kind: 'bash', command: ran, description: says },
            at: NEXT,
          },
          { kind: 'tool_result', id: 'b1', ok: true, detail: '7', at: NEXT },
          {
            kind: 'tool',
            id: 'b2',
            name: 'Bash',
            does: { kind: 'bash', command: asked, description: wants },
            at: NEXT,
          },
          {
            kind: 'ask',
            id: 'q1',
            call: 'b2',
            tool: 'Bash',
            does: { kind: 'bash', command: asked, description: wants },
            at: NEXT,
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  // The row says what the call is for, all of it, and leaves the shell to its sheet.
  const row = page.locator('.entry.tool');
  await expect(row).toContainText(says);
  await expect(row).not.toContainText('git -C');
  // What is approved is the command, whatever the session says it is for.
  const card = page.locator('app-ask-card');
  await expect(card).toContainText(wants);
  await expect(card).toContainText(asked);
  await expectNoClippedText(page, testInfo, '.entry.tool');
  await expectNoClippedText(page, testInfo, 'app-ask-card');
  await expectCleanLayout(page, testInfo, { allow: BUSY_BAR });

  await row.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.getByRole('heading')).toHaveText(says);
  await expect(sheet.locator('.raw')).toHaveText(ran);
});

test('a call whose files did not end up as predicted says so @ phone width', async ({
  page,
}, testInfo) => {
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          {
            kind: 'tool',
            id: 'b1',
            name: 'Bash',
            does: { kind: 'bash', command: 'echo x > a' },
            at: NEXT,
          },
          {
            kind: 'edited',
            call: 'b1',
            hunks: [{ path: '/home/example/Code/a', before: '', after: 'x\n' }],
          },
          { kind: 'tool_result', id: 'b1', ok: true, detail: '', at: NEXT },
          { kind: 'diverged', call: 'b1', paths: ['/home/example/Code/a'] },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  const row = page.locator('.entry.tool');
  await expect(row.locator('mat-icon.diverged')).toBeVisible();
  await expect(row.locator('mat-icon.edited')).toHaveCount(0);
  await row.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.locator('.diverged')).toContainText('did not end up as predicted');
  await settleTransforms(page);
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('a prediction that assumed an unknown program harmless says which @ phone width', async ({
  page,
}, testInfo) => {
  const command = "python3 edit.py && scripts/dev bash -c 'cd lean && lake build'";
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          { kind: 'tool', id: 'b1', name: 'Bash', does: { kind: 'bash', command }, at: NEXT },
          {
            kind: 'edited',
            call: 'b1',
            hunks: [
              {
                path: '/home/example/Code/health/lean/Verified/Hsmm/StationChain.lean',
                before: '  let fast := fun (k : Nat) => match moving[k]?.getD none with\n',
                after: '  let fast : Nat → Bool := fun k => match moving[k]?.getD none with\n',
                assumed: { before: [], after: ['dev'] },
              },
            ],
          },
          { kind: 'tool_result', id: 'b1', ok: true, detail: '', at: NEXT },
          {
            kind: 'diverged',
            call: 'b1',
            paths: ['/home/example/Code/health/lean/Verified/Hsmm/StationChain.lean'],
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  // The sheet copies what the row holds when it opens: wait for the prediction.
  const row = page.locator('.entry.tool');
  await expect(row.locator('mat-icon.diverged')).toBeVisible();
  await row.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.locator('.assumed')).toHaveText('If dev, run after, left it alone.');
  await expect(sheet.locator('.diverged')).toContainText('a program it assumed harmless');
  await settleTransforms(page);
  await page.screenshot({ path: testInfo.outputPath('conditional.png') });
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('a file one of several texts shows each outcome @ phone width', async ({ page }, testInfo) => {
  const command = 'if grep -q x f; then echo a > o; else echo b > o; fi';
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          { kind: 'tool', id: 'b1', name: 'Bash', does: { kind: 'bash', command }, at: NEXT },
          {
            kind: 'edited',
            call: 'b1',
            hunks: [
              {
                path: '/home/example/Code/o',
                before: 'old\n',
                after: 'a\n',
                alternative: { at: 1, of: 2 },
              },
              {
                path: '/home/example/Code/o',
                before: 'old\n',
                after: 'b\n',
                alternative: { at: 2, of: 2 },
              },
            ],
          },
          { kind: 'tool_result', id: 'b1', ok: true, detail: '', at: NEXT },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  const row = page.locator('.entry.tool');
  await expect(row.locator('mat-icon.edited')).toBeVisible();
  await row.locator('button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.locator('.assumed')).toHaveText([
    'Outcome 1 of 2: which arm of an if runs is not known.',
    'Outcome 2 of 2: which arm of an if runs is not known.',
  ]);
  await settleTransforms(page);
  await page.screenshot({ path: testInfo.outputPath('outcomes.png') });
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('an edit waiting for permission can be read before it is allowed @ phone width', async ({
  page,
}, testInfo) => {
  const does = {
    kind: 'edit',
    path: '/home/example/Code/memview/console/src/usage.rs',
    before: 'const EVERY: Duration = Duration::from_secs(300);',
    after: 'const EVERY: Duration = Duration::from_secs(60);',
    everywhere: false,
  } satisfies Call;
  await mockRunner(page);
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          { kind: 'tool', id: 'e1', name: 'Edit', does, at: NEXT },
          {
            kind: 'ask',
            id: 'q1',
            call: 'e1',
            tool: 'Edit',
            does,
            title: 'Edit usage.rs',
            at: NEXT,
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  const card = page.locator('app-ask-card');
  await expect(card.getByRole('button', { name: 'allow' })).toBeVisible();
  await card.locator('button.opens').click();
  const sheet = page.locator('app-diff-sheet');
  await sheet.waitFor();
  await settleTransforms(page);
  await expect(sheet.locator('.who')).toHaveText('usage.rs');
  await expect(sheet.locator('.line.gone')).toContainText('from_secs(300)');
  await expect(sheet.locator('.line.added')).toContainText('from_secs(60)');
  await expectCleanLayout(page, testInfo, { root: 'mat-bottom-sheet-container' });
});

test('a workflow opens on its agents by phase, and an agent on its transcript @ phone width', async ({
  page,
}, testInfo) => {
  const run = 'wf_0480c7f6-60f';
  const task = 'wpzk9pgqb';
  const working = 'a3ce095293b0f6627';
  await mockRunner(page);
  await page.route('**/api/state', (r) =>
    r.fulfill({
      json: {
        ...STATE,
        sessions: STATE.sessions.map((one) =>
          one.id === RUNNING.id
            ? {
                ...one,
                background: 1,
                running: [{ tool: 'Workflow', label: 'comment-pass-1721', task }],
              }
            : one,
        ),
      } satisfies Overview,
    }),
  );
  await routeStream(page, (r) =>
    r.fulfill({
      contentType: 'text/event-stream',
      body: (
        [
          { kind: 'started', model: 'claude-opus-5[1m]', cwd: '/home/example/Code', tools: 14 },
          {
            kind: 'tool',
            id: 'w1',
            name: 'Workflow',
            does: { kind: 'workflow', name: 'comment-pass-1721' },
            at: NEXT,
          },
          {
            kind: 'tool_result',
            id: 'w1',
            ok: true,
            detail: `Workflow launched in background. Task ID: ${task}\nSummary: Rewrite long comment blocks\nRun ID: ${run}`,
            at: NEXT,
          },
        ] satisfies Timed[]
      )
        .map((event) => `data: ${JSON.stringify(event)}\n\n`)
        .join(''),
    }),
  );
  const command =
    'cd /home/example/Code/xinutec-infra && cargo test --workspace --all-targets -- --test-threads=1 plan::runner::observe';
  await page.route(`**/api/sessions/*/workflows/${run}`, (r) =>
    r.fulfill({
      json: {
        phases: [
          {
            title: 'Rewrite',
            agents: [
              { id: 'af4359a23fcc0ae33', label: 'comments:core', done: true },
              {
                id: working,
                label: 'comments:runner',
                done: false,
                latest: {
                  kind: 'tool',
                  id: 't9',
                  name: 'Bash',
                  does: { kind: 'bash', command },
                  at: NEXT,
                },
              },
            ],
          },
        ],
      } satisfies Run,
    }),
  );
  await page.route(`**/api/sessions/*/workflows/${run}/agents/${working}*`, (r) =>
    r.fulfill({
      json: new URL(r.request().url()).searchParams.has('after')
        ? ({ events: [], from: 900, to: 900 } satisfies Stretched)
        : ({
            events: [
              { kind: 'prompt', text: 'You are doing part of a comment pass.', at: NEXT },
              { kind: 'text', text: 'Reading the runner first.', at: NEXT },
              {
                kind: 'tool',
                id: 't8',
                name: 'Read',
                does: {
                  kind: 'other',
                  shown: '/home/example/Code/xinutec-infra/plan/runner/src/act.rs',
                },
                at: NEXT,
              },
              { kind: 'tool_result', id: 't8', ok: true, detail: 'fn act() {}', at: NEXT },
              { kind: 'tool', id: 't9', name: 'Bash', does: { kind: 'bash', command }, at: NEXT },
            ],
            from: 0,
            to: 900,
          } satisfies Stretched),
    }),
  );
  await page.goto(`/s/${RUNNING.id}`);

  await page.locator('.entry.tool a.opens', { hasText: 'comment-pass-1721' }).click();
  await expect(page).toHaveURL(new RegExp(`/s/${RUNNING.id}/w/${run}\\?task=${task}`));
  const view = page.locator('app-workflow-view');
  await expect(view.locator('h2 .title')).toHaveText('Rewrite');
  await expect(view.locator('h2 .tally')).toHaveText('1/2 done');
  await expect(view.locator('.agent[data-state="done"] .label')).toHaveText('comments:core');
  const busy = view.locator('.agent[data-state="working"]');
  await expect(busy.locator('mat-spinner')).toBeVisible();
  await expect(busy.locator('.doing')).toContainText('Bash');
  await expect(page.locator('ui-scaffold h1')).toHaveText('comment-pass-1721');
  await expectUpInTheBar(page);
  await expectCleanLayout(page, testInfo);
  await expectNoClippedText(page, testInfo, 'app-workflow-view');
  await page.screenshot({ path: testInfo.outputPath('workflow.png') });

  await busy.click();
  const agent = page.locator('app-agent-view');
  await expect(agent.locator('.entry.asked .who')).toHaveText('workflow');
  await expect(agent.locator('.entry.said')).toContainText('Reading the runner first.');
  await expect(agent.locator('.entry.tools .count')).toContainText('2 tool calls');
  await expect(agent.locator('.entry.tools .running')).toContainText('1 running');
  await expect(page.locator('ui-scaffold h1')).toHaveText('comments:runner');
  await expectUpInTheBar(page);
  await expectCleanLayout(page, testInfo);
  await page.screenshot({ path: testInfo.outputPath('agent.png') });

  // Its command opens on its steps, as one of the session's own does.
  const words = [{ text: 'Run ', code: false }];
  const phrase: Phrase = { words, role: 'asks', reads: false };
  await page.route(`**/api/sessions/*/workflows/${run}/agents/${working}/printed/t9`, (r) =>
    r.fulfill({
      json: {
        parts: [{ by: [{ command, silent: false, phrase }], lines: [], more: 0, sure: true }],
        running: true,
        gone: false,
        edits: [
          { path: '/home/example/Code/memview/README.md', before: 'one line', after: 'two lines' },
        ],
      } satisfies Printed,
    }),
  );
  await openTools(page);
  await agent.locator('.entry.tool button.opens').click();
  const sheet = page.locator('app-command-sheet');
  await expect(sheet.locator('app-steps details')).toHaveCount(1);
  // Nobody recorded what it changed, so that is as the command says it.
  await expect(sheet.locator('.assumed')).toHaveText(
    'Read from the command. The files were not looked at.',
  );
  await expect(sheet.locator('.file')).toContainText('README.md');
  await expect(sheet.locator('app-diff .line')).toHaveText(['− one line', '+ two lines']);
  await settleTransforms(page);
  await expectCleanLayout(page, testInfo, { root: SHEET });
  await page.screenshot({ path: testInfo.outputPath('command.png') });
  await page.keyboard.press('Escape');
  await expect(page.locator('app-command-sheet')).toHaveCount(0);

  await page.getByLabel('back').click();
  await expect(page).toHaveURL(new RegExp(`/s/${RUNNING.id}/w/${run}\\?task=${task}`));
  await expect(view.locator('h2 .title')).toHaveText('Rewrite');
});
