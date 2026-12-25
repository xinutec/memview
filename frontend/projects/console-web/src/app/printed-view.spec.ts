import { TestBed } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import type { Printed } from './models';
import { PrintedView } from './printed-view';

const part = (command: string, lines: string[], more: Partial<Printed> = {}): Printed => ({
  by: [{ command, silent: lines.length === 0 }],
  lines,
  more: 0,
  sure: true,
  ...more,
});

async function drawn(...printed: Printed[]) {
  const fixture = TestBed.createComponent(PrintedView);
  fixture.componentRef.setInput('printed', printed);
  await fixture.whenStable();
  const host: unknown = fixture.nativeElement;
  if (!(host instanceof HTMLElement)) throw new Error('the fixture rendered no element');
  const all = (selector: string) =>
    [...host.querySelectorAll(selector)].map((it) =>
      it.textContent.trim().replace(/[^\S\n]*\n[^\S\n]*/g, '\n'),
    );
  const press = async () => {
    host.querySelector('button')?.click();
    await fixture.whenStable();
  };
  return { all, press };
}

describe('what a call printed', () => {
  it('has each command over its lines, and what an echo says as a heading', async () => {
    const { all } = await drawn(
      part('cd /repo', []),
      part('echo "== a"', ['== a']),
      part('cat a', ['one', 'two']),
    );
    expect(all('.command')).toEqual(['cd /repo', 'cat a']);
    expect(all('.silent .command')).toEqual(['cd /repo']);
    expect(all('.heading')).toEqual(['== a']);
    expect(all('.lines')).toEqual(['one\ntwo']);
    expect(all('.note')).toEqual([]);
  });

  it('says once that some lines are only likely the ones of a command', async () => {
    const { all } = await drawn(
      part('cat a', ['one'], { sure: false }),
      part('cat b', ['two'], { sure: false }),
      part('cd /repo', [], { sure: false }),
    );
    expect(all('.likely .lines')).toEqual(['one', 'two']);
    expect(all('.note')).toHaveLength(1);
  });

  it('draws the first of a long output, and all of it when asked', async () => {
    const lines = Array.from({ length: 30 }, (_, at) => `line ${at}`);
    const { all, press } = await drawn(part('cat a', lines, { more: 5 }));
    expect(all('.lines')[0]?.split('\n')).toHaveLength(12);
    expect(all('button')).toEqual(['23 more lines']);
    await press();
    expect(all('.lines')[0]?.split('\n')).toHaveLength(30);
    expect(all('button')).toEqual([]);
    expect(all('.note')).toEqual(['… and 5 more lines.']);
  });

  it('counts rows of a phone, and does not fold away only a line or two', async () => {
    const { all, press } = await drawn(
      part('ls | tr', ['a '.repeat(2_000)]),
      part(
        'cat a',
        Array.from({ length: 14 }, () => 'x'),
      ),
    );
    expect(all('.lines').map((text) => text.length < 600)).toEqual([true, true]);
    expect(all('.lines')[1]?.split('\n')).toHaveLength(14);
    expect(all('button')).toEqual(['The whole line']);
    await press();
    expect(all('.lines')[0]).toHaveLength(3_999);
  });
});
