import { TestBed } from '@angular/core/testing';
import { describe, expect, it } from 'vitest';

import { DiffView } from './diff-view';

const numbered = (count: number) =>
  Array.from({ length: count }, (_, at) => `line ${at + 1}\n`).join('');

function drawn(before: string, after: string, brief: boolean) {
  const fixture = TestBed.createComponent(DiffView);
  fixture.componentRef.setInput('change', { path: '/a', before, after, everywhere: false });
  fixture.componentRef.setInput('brief', brief);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  return {
    lines: () => host.querySelectorAll('.line').length,
    more: () => host.querySelector('button'),
    settle: () => fixture.detectChanges(),
  };
}

describe('DiffView', () => {
  it('draws a new file by its first lines, and the rest when asked', () => {
    const view = drawn('', numbered(40), true);
    expect(view.lines()).toBe(12);
    expect(view.more()?.textContent).toContain('28 more lines');
    view.more()?.click();
    view.settle();
    expect(view.lines()).toBe(40);
    expect(view.more()).toBeNull();
  });

  it('draws a change to a file whole, and a new file opened on its own', () => {
    expect(drawn('x\n', numbered(40), true).lines()).toBe(41);
    expect(drawn('', numbered(40), false).lines()).toBe(40);
    // A few lines more take no less room than the button.
    expect(drawn('', numbered(15), true).lines()).toBe(15);
  });
});
