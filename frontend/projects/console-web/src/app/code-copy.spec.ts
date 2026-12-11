import { Clipboard } from '@angular/cdk/clipboard';
import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

import { ConsoleApi } from './console-api';
import { EntryRow } from './entry-row';
import { Folding } from './folding';

/**
 * The copy button on a code block, as the transcript shows one: through the row
 * that renders a session's words, which is where the directive is used.
 */
describe('a copy button on code blocks', () => {
  const copied: string[] = [];

  beforeEach(() => {
    copied.length = 0;
    TestBed.configureTestingModule({
      imports: [EntryRow],
      providers: [
        { provide: Clipboard, useValue: { copy: (text: string) => copied.push(text) > 0 } },
        { provide: ConsoleApi, useValue: {} },
      ],
    });
  });
  afterEach(() => vi.useRealTimers());

  async function said(text: string) {
    const fixture = TestBed.createComponent(EntryRow);
    fixture.componentRef.setInput('entry', { kind: 'said', text });
    fixture.componentRef.setInput('folding', new Folding());
    fixture.componentRef.setInput('pictureAt', () => '');
    await fixture.whenStable();
    const host: unknown = fixture.nativeElement;
    if (!(host instanceof HTMLElement)) throw new Error('not drawn');
    return { fixture, host };
  }

  const buttons = (host: HTMLElement) => Array.from(host.querySelectorAll('.code button'));

  it('copies a block exactly, entities and indentation as written', async () => {
    const { host } = await said(
      'Run this:\n\n```sh\nif [ "$a" < 3 ]; then\n  echo "<&>"\nfi\n```\n\nand then that.',
    );
    const [button, ...more] = buttons(host);
    expect(more).toHaveLength(0);
    if (!(button instanceof HTMLButtonElement)) throw new Error('no button');
    button.click();
    expect(copied).toEqual(['if [ "$a" < 3 ]; then\n  echo "<&>"\nfi']);
  });

  it('puts one on every block and none on inline code', async () => {
    const { host } = await said('Use `x` here.\n\n```\none\n```\n\n```\ntwo\n```');
    expect(buttons(host)).toHaveLength(2);
    expect(host.querySelectorAll('p code')).toHaveLength(1);
  });

  it('keeps the button out of the block, so a selection of the code does not pick it up', async () => {
    const { host } = await said('```\nonly this\n```');
    expect(host.querySelector('pre')?.textContent).toBe('only this\n');
  });

  it('follows the text as it streams in', async () => {
    const { fixture, host } = await said('Partial');
    expect(buttons(host)).toHaveLength(0);
    fixture.componentRef.setInput('entry', {
      kind: 'said',
      text: 'Partial\n\n```\nnow a block\n```',
    });
    await fixture.whenStable();
    const [button] = buttons(host);
    if (!(button instanceof HTMLButtonElement)) throw new Error('no button');
    button.click();
    expect(copied).toEqual(['now a block']);
  });

  it('says it copied, then goes back to offering to', async () => {
    const { fixture, host } = await said('```\nx\n```');
    // Once drawn: Angular's own scheduling waits on real timers.
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout'] });
    const [button] = buttons(host);
    if (!(button instanceof HTMLButtonElement)) throw new Error('no button');
    button.click();
    fixture.detectChanges();
    expect(button.getAttribute('aria-label')).toBe('copied');
    vi.advanceTimersByTime(1500);
    fixture.detectChanges();
    expect(button.getAttribute('aria-label')).toBe('copy this code');
  });
});
