import { Component, computed, input, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';

import { lines } from './diff';
import type { Change } from './models';

/** What each kind of line is marked with, so it reads without colour too. */
const MARK = { same: ' ', gone: '−', added: '+' } as const;

/** How many lines of a new file stand for it. */
const NEW = 12;

/** One change as diff lines: removed and added, unchanged lines muted. */
@Component({
  selector: 'app-diff',
  templateUrl: './diff-view.html',
  styleUrl: './diff-view.scss',
  imports: [MatButtonModule],
})
export class DiffView {
  readonly change = input.required<Change>();
  /** Whether a new file is drawn by its first lines, one among other changes. */
  readonly brief = input(false);
  protected readonly whole = signal(false);

  private readonly all = computed(() => lines(this.change()));
  protected readonly left = computed(() => {
    const over = this.all().length - NEW;
    return this.brief() && !this.change().before && !this.whole() && over > 3 ? over : 0;
  });
  protected readonly lines = computed(() => (this.left() ? this.all().slice(0, NEW) : this.all()));
  protected readonly mark = MARK;
}
