import { describe, expect, it } from 'vitest';

import { byRepository, callsOf, inShort, keyOf, placed, standings, summed } from './did';
import type { Act, Changed, Checked, Done, Entry, Ran } from './models';
import { blocks } from './transcript';

/** A file of the repository `memview`, or of none where its path does not say so. */
const file = (path: string, more: Partial<Changed> = {}): Changed => ({
  path,
  ...(path.includes('/memview/') && { repo: 'memview', within: path.split('/memview/')[1] }),
  added: 1,
  removed: 0,
  calls: ['c1'],
  ...more,
});
const did = (more: Partial<Done>): Done => ({
  at: 0,
  message: 'm1',
  said: 'Go',
  latest: true,
  calls: 1,
  failed: 0,
  running: 0,
  changed: [],
  checked: [],
  commits: [],
  outside: [],
  ...more,
});
const check = (name: string, runs: Ran[], gated = false): Checked => ({ name, runs, gated });
const passed: Ran = { call: 'c1', ok: true, says: '69 passed' };
const failed: Ran = { call: 'c2', ok: false, says: '1 failed' };
const unread: Ran = { call: 'c3' };
const act = (name: string, calls = 1, lost = 0, on: string[] = [], at?: string): Act => ({
  did: name,
  on,
  ...(at !== undefined && { at }),
  calls: Array.from({ length: calls }, (_, at) => `c${at}`),
  failed: lost,
});

describe('a message in short', () => {
  it('counts what changed and how the checks stand, and names what left the files', () => {
    const commit = { sha: 'b5f2b2f', subject: 'x', repo: 'memview', files: 2, call: 'c1' };
    expect(
      inShort(
        did({
          changed: [
            file('/home/example/Code/memview/a.rs'),
            file('/home/example/Code/memview/b.rs'),
            file('/home/example/scratch/fix.py'),
          ],
          checked: [
            check('tests', [failed, passed]),
            check('clippy', [passed, failed]),
            check('tsc', [unread]),
          ],
          commits: [commit],
          outside: [
            act('Tapped the screen'),
            act('Edited task', 2, 0, ['#7', '#9']),
            act('Pushed', 1, 0, ['memview']),
            act('Restarted', 1, 0, ['health'], 'on isis'),
          ],
        }),
      ),
    ).toBe(
      '2 files · 1 check passing, 1 failing · committed, pushed memview, edited task #7 and #9, 2 more',
    );
  });

  it('names what an act was done to where that is short, and else where it was done', () => {
    const long = act('Changed files', 1, 0, ['/etc/a/long/way/down/to/this.conf'], 'on isis');
    expect(inShort(did({ outside: [long] }))).toBe('changed files on isis');
    const all = act('Restarted', 1, 0, ['health', 'recall', 'home'], 'on isis');
    expect(inShort(did({ outside: [all] }))).toBe('restarted health +2');
    const settings = act("Applied the system's settings", 1, 0, [], 'on isis');
    expect(inShort(did({ outside: [settings] }))).toBe("applied the system's settings on isis");
  });

  it('says one of a thing as one, and only what there is', () => {
    expect(inShort(did({ changed: [file('/home/example/Code/memview/a.rs')] }))).toBe('1 file');
    expect(inShort(did({ checked: [check('tests', [failed])] }))).toBe('1 check failing');
  });

  it('says nothing for a message whose calls only looked, or whose one act failed', () => {
    expect(inShort(did({ calls: 24 }))).toBe('');
    expect(inShort(did({ outside: [act('Pushed', 1, 1)] }))).toBe('');
  });
});

describe('where it is said', () => {
  const ask = (id: string): Entry => ({ kind: 'asked', id, text: id });
  const say = (text: string): Entry => ({ kind: 'said', text });
  const day: Entry = { kind: 'day', text: 'Thu 24 Dec' };
  const done = (message: string, at: number, more: Partial<Done> = {}): Done =>
    did({ message, at, changed: [file(`/x/memview/${message}.rs`)], ...more });
  const drawn = (entries: readonly Entry[], ...dids: Done[]): string[] =>
    summed(blocks(entries), new Map(dids.map((one) => [one.message, one]))).map((block) => {
      if (block.kind === 'done') return `${block.at}: ${block.words}`;
      return block.kind === 'one' && 'text' in block.entry ? (block.entry.text ?? '') : '';
    });

  it('is the end of the work on each message, above the next one or below everything', () => {
    const all = [ask('m1'), say('a'), say('b'), day, ask('m2'), say('c')];
    expect(drawn(all, done('m2', 20), done('m1', 10))).toEqual([
      'm1',
      'a',
      'b',
      '10: 1 file',
      'Thu 24 Dec',
      'm2',
      'c',
      '20: 1 file',
    ]);
  });

  it('is not at what a compaction writes in between, nor at a slash command', () => {
    const all = [ask('m1'), say('a'), { kind: 'asked', text: 'summary' } as const, say('b')];
    expect(drawn(all, done('m1', 10))).toEqual(['m1', 'a', 'summary', 'b', '10: 1 file']);
  });

  it('is there for the message the rows begin in the middle of too', () => {
    const all = [say('a'), ask('m2'), say('b')];
    expect(drawn(all, done('m1', 10), done('m2', 20))).toEqual([
      'a',
      '10: 1 file',
      'm2',
      'b',
      '20: 1 file',
    ]);
    expect(drawn([say('a')], done('m1', 10))).toEqual(['a', '10: 1 file']);
  });

  it('is above a message that only waits to be read, and nowhere where nothing was done', () => {
    const waits: Entry = {
      kind: 'asked',
      id: 'w',
      text: 'w',
      waiting: { line: 'sent', icon: 'done' },
    };
    expect(drawn([ask('m1'), say('a'), waits], done('m1', 10))).toEqual([
      'm1',
      'a',
      '10: 1 file',
      'w',
    ]);
    expect(drawn([ask('m1'), say('a'), ask('m2')], done('m1', 10, { changed: [] }))).toEqual([
      'm1',
      'a',
      'm2',
    ]);
  });
});

describe('the files', () => {
  it('are named, and placed in their repository or by their whole path', () => {
    expect(placed(file('/home/example/Code/memview/reader/src/lint.rs'))).toEqual({
      name: 'lint.rs',
      folder: 'memview/reader/src',
    });
    expect(placed(file('/home/example/scratch/fix.py'))).toEqual({
      name: 'fix.py',
      folder: '/home/example/scratch',
    });
  });

  it('go by repository, the fullest first, then what nobody followed, and scratch last', () => {
    const names = byRepository([
      file('/x/scratch/fix.py', { added: 900 }),
      file('/x/tui/big.rs', { repo: 'tui', within: 'big.rs', added: 500 }),
      file('/x/memview/unseen.rs', { calls: [], added: 80 }),
      file('/x/memview/small.rs', { added: 2 }),
      file('/x/memview/large.rs', { added: 9 }),
    ]).map((one) => placed(one).name);
    expect(names).toEqual(['large.rs', 'small.rs', 'unseen.rs', 'big.rs', 'fix.py']);
  });
});

describe('the checks', () => {
  it('stand as their last run came out, and say what came before it', () => {
    const says = standings([
      check('quiet', [{ call: 'c1', ok: true }]),
      check('never read', [unread]),
      check('mended', [failed, failed, unread, passed]),
      check('broken', [passed, failed]),
      check('lost', [passed, unread]),
      check('gated', [passed, failed], true),
    ]).map((one) => [one.check.name, one.stand, one.says]);
    expect(says).toEqual([
      ['broken', 'failed', '1 failed'],
      ['quiet', 'passed', 'passed'],
      ['mended', 'passed', '69 passed, after 2 failed'],
      ['gated', 'passed', '1 failed, then the commit gate passed'],
      ['never read', 'unread', 'result not read'],
      ['lost', 'unread', 'last result not read; before that, 69 passed'],
    ]);
  });

  it('do not count as failing once the gate has passed, and are known by where they ran', () => {
    expect(inShort(did({ checked: [check('tests', [failed], true)] }))).toBe('1 check passing');
    expect(keyOf({ ...check('tests', [failed]), repo: 'memview' })).toBe('memview:tests');
  });
});

describe('the calls behind it', () => {
  it('are drawn as the transcript draws them, each with what it was to change', () => {
    const calls = callsOf([
      { kind: 'tool', id: 'c1', name: 'Bash', does: { kind: 'bash', command: 'ls' }, at: 1 },
      { kind: 'tool_result', id: 'c1', ok: true, detail: 'a', at: 2 },
      { kind: 'edited', call: 'c1', hunks: [{ path: '/a', before: 'x', after: 'y' }] },
    ]);
    expect([...calls.keys()]).toEqual(['c1']);
    expect(calls.get('c1')).toMatchObject({
      ok: true,
      hunks: [{ path: '/a', before: 'x', after: 'y', everywhere: false }],
    });
  });
});
