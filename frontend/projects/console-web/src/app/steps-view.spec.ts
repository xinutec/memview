import { TestBed } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import type { Part, Phrase, Printed } from './models';
import { StepsView } from './steps-view';

type Prompt = Part['by'][number];

/** A phrase, every second piece of it code. */
const told = (role: Phrase['role'], ...words: string[]): Phrase => ({
  words: words.map((text, at) => ({ text, code: at % 2 === 1 })),
  role,
  reads: false,
});
const ran = (command: string, phrase: Phrase, more: Partial<Prompt> = {}): Prompt => ({
  command,
  silent: false,
  phrase,
  ...more,
});
const echo = (text: string, role: 'heading' | 'says' = 'heading') =>
  part([ran(`echo "${text}"`, told(role))], [text]);
const cd = (dir: string) => part([ran(`cd ${dir}`, told('place', `in ${dir}`), { silent: true })]);
const search = ran('grep -n x a.rs | head -5', told('asks', 'Search ', 'a.rs', ' for ', 'x'));
const change = ran("sed -i '' s/a/b/ a.rs", told('does', 'Change ', 'a.rs'), { silent: true });

function part(by: Prompt[], lines: string[] = [], more: Partial<Part> = {}): Part {
  return { by, lines, more: 0, sure: true, ...more };
}

async function drawn(parts: Part[], more: Partial<Printed> = {}) {
  const fixture = TestBed.createComponent(StepsView);
  fixture.componentRef.setInput('printed', {
    parts,
    running: false,
    gone: false,
    edits: [],
    ...more,
  });
  await fixture.whenStable();
  const host: unknown = fixture.nativeElement;
  if (!(host instanceof HTMLElement)) throw new Error('the fixture rendered no element');
  const text = (it: Element) => it.textContent.trim().replace(/[^\S\n]*\n\s*/g, '');
  const all = (selector: string) => [...host.querySelectorAll(selector)].map(text);
  /** Each row as its kind and its words, a step's with what came of it. */
  const rows = () =>
    [...host.children].map((row) => {
      const step = row.querySelector('summary');
      if (!step) return `${row.className}: ${row.textContent.trim()}`;
      const said = [...step.querySelectorAll('.words')].map(text).join(' + ');
      const result = step.querySelector('.result');
      return result ? `${said} → ${text(result)}` : said;
    });
  return { all, rows };
}

describe('the steps of a call', () => {
  it('has each in words, with what came of it', async () => {
    const { rows, all } = await drawn([
      cd('~/Code/health'),
      part([search], ['3: x', '9: x']),
      part([change]),
      part([ran('wc -l < a.rs', told('asks', 'Count the lines of ', 'a.rs'))], ['     120']),
      part([ran('grep y a.rs', told('asks', 'Search ', 'a.rs', ' for ', 'y'))]),
    ]);
    expect(rows()).toEqual([
      'place: in ~/Code/health',
      'Search a.rs for x',
      'Change a.rs',
      'Count the lines of a.rs → 120',
      'Search a.rs for y → nothing',
    ]);
    expect(all('.preview')).toEqual(['3: x9: x']);
    expect(all('summary .code')).toContain('a.rs');
  });

  it('shows the first lines of what came out, and of a text that was read only how long', async () => {
    const lines = Array.from({ length: 30 }, (_, at) => `line ${at}`);
    const cut = { ...search, phrase: { ...search.phrase, cut: { first: 30 } } };
    const read = ran('cat a.rs', { ...told('asks', 'Read ', 'a.rs'), reads: true });
    const { rows, all } = await drawn([
      part([cut], ['', ...lines.slice(1)]),
      part([read], lines, { more: 370 }),
    ]);
    expect(rows()).toEqual(['Search a.rs for x → first 30 lines', 'Read a.rs → 400 lines']);
    // Not from an empty line.
    expect(all('.preview')).toEqual(['line 1line 2line 3line 4']);
  });

  it('has what an echo says over what follows it, or as the last word', async () => {
    const { rows } = await drawn([
      echo('== tests =='),
      part([change]),
      echo('rc=0', 'says'),
      echo('took 3 s', 'says'),
      part([change]),
      echo('done'),
    ]);
    expect(rows()).toEqual([
      'heading: tests',
      'Change a.rs',
      'says: rc=0\ntook 3 s',
      'Change a.rs',
      'says: done',
    ]);
  });

  it('puts commands that nothing tells apart together, and says which lines are only likely', async () => {
    const { rows, all } = await drawn([
      part([ran('echo a', told('heading')), search, change], ['one']),
      part([search], ['two'], { sure: false }),
    ]);
    expect(rows()).toEqual(['Search a.rs for x + Change a.rs → one', 'Search a.rs for x']);
    expect(all('.preview.likely')).toEqual(['two']);
  });

  it('says once where the steps run, and only where some do', async () => {
    const there = (it: Prompt): Prompt => ({ ...it, host: 'isis' });
    const { rows } = await drawn([
      part([there(change)]),
      part([there(change)]),
      cd('/srv'),
      part([change, there(change)], ['one']),
      part([change]),
      cd('~/Code'),
    ]);
    expect(rows()).toEqual([
      'place: on isis',
      'Change a.rs',
      'Change a.rs',
      'place: on this machine again, in /srv',
      'Change a.rs + Change a.rs on isis → one',
      'place: on this machine again',
      'Change a.rs',
    ]);
  });

  it('does not take what is not there to read for nothing', async () => {
    const running = await drawn([part([search])], { running: true });
    expect(running.rows()).toEqual([
      'Search a.rs for x',
      'note: Still running: this is what it has printed so far.',
    ]);
    const gone = await drawn([part([search])], { gone: true });
    expect(gone.rows()).toEqual([
      'Search a.rs for x',
      'note: What it printed is not kept any more.',
    ]);
  });

  it('opens a step on its command, what led up to it, and all it printed', async () => {
    const lines = ['one', 'two', 'three', 'four', 'five'];
    const program = ran("python3 - <<'E'", told('asks', 'Run a Python program'), {
      given: 'print(1)\nprint(2)',
    });
    const { all } = await drawn([
      part([ran('x=1', told('aside'), { silent: true })]),
      part([program], lines),
      part([change]),
    ]);
    expect(all('details app-printed')).toHaveLength(2);
    expect(all('details:first-of-type .command')).toEqual(['x=1', "python3 - <<'E'"]);
    expect(all('details:first-of-type .given')).toEqual(['print(1)print(2)']);
    expect(all('details:first-of-type .lines')).toEqual([lines.join('')]);
  });
});
