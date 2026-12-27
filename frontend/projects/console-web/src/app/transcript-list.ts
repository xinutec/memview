import {
  Component,
  DestroyRef,
  ElementRef,
  afterNextRender,
  inject,
  input,
  output,
  signal,
  viewChild,
} from '@angular/core';
import { MatMiniFabButton } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';

import { DoneRow } from './done-row';
import { EntryRow } from './entry-row';
import { Folding } from './folding';
import { type Asked, type Change, type Entry, type ToolCall } from './models';
import { RunRow } from './run-row';
import { type Block } from './transcript';

/**
 * A transcript's rows: runs of tool calls folded into one row, what a message
 * came to, and every other entry as its own. The host is the list, so the page that
 * scrolls it keeps its own scrolling; an "earlier" row is projected in at the top.
 */
@Component({
  selector: 'ol[app-transcript]',
  templateUrl: './transcript-list.html',
  styleUrl: './transcript-list.scss',
  imports: [DoneRow, EntryRow, MatIconModule, MatMiniFabButton, RunRow],
})
export class TranscriptList {
  readonly blocks = input.required<readonly Block[]>();
  readonly folding = input.required<Folding>();
  readonly pictureAt = input.required<(name: string) => string>();
  /** A clock the parent ticks while something is running. */
  readonly now = input(0);
  /** The picture currently shown full size, by name. */
  readonly full = input<string | undefined>(undefined);
  /** Who a prompt came from, as its row says. */
  readonly asker = input('you');

  /** The list element, which the page scrolls. */
  readonly host = inject<ElementRef<HTMLElement>>(ElementRef);

  readonly parse = output<ToolCall>();
  readonly diff = output<Change>();
  readonly enlarge = output<string>();
  readonly takeBack = output<Asked>();
  /** The reader asked for the end, and is at the end of what is here. */
  readonly toEnd = output();

  private readonly end = viewChild.required<ElementRef<HTMLElement>>('end');
  /** The end is out of sight, by more than a glance down. */
  protected readonly away = signal(false);

  constructor() {
    const until = inject(DestroyRef);
    afterNextRender(() => {
      if (typeof IntersectionObserver === 'undefined') return;
      // Told by where the end is, not by scrolling: what arrives moves it too.
      const watch = new IntersectionObserver(
        (seen) => this.away.set(!seen.at(-1)?.isIntersecting),
        { root: this.host.nativeElement, rootMargin: '0px 0px 50% 0px' },
      );
      watch.observe(this.end().nativeElement);
      until.onDestroy(() => watch.disconnect());
    });
  }

  /** As a finger would: at the end, the page follows what arrives again. */
  protected down(): void {
    const box = this.host.nativeElement;
    box.scrollTop = box.scrollHeight;
    this.toEnd.emit();
  }

  protected shown(block: Block): readonly Entry[] {
    if (block.kind === 'one') return [block.entry];
    if (block.kind === 'done') return [];
    return this.folding().opensRun(block.key) ? block.entries : [];
  }
}
