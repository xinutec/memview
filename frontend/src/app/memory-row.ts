import { Component, ElementRef, afterRenderEffect, computed, inject, input } from '@angular/core';
import { Params, RouterLink } from '@angular/router';

import { Card, Hit } from './models';

/** One memory in a list: what it is called, what it says, how much it is read. */
@Component({
  selector: 'app-memory-row',
  imports: [RouterLink],
  templateUrl: './memory-row.html',
  styleUrl: './memory-row.scss',
})
export class MemoryRow {
  readonly card = input.required<Card | Hit>();
  /** Whether the list mixes subjects, so that a row says its own. */
  readonly withSubject = input(false);
  /** Whether it is the one on view beside the list. */
  readonly chosen = input(false);
  /** What list it is in, for the address it leads to. */
  readonly from = input<Params>();

  /** Where its text has what was searched for, as inline HTML. */
  protected readonly passage = computed(() => {
    const card = this.card();
    return 'passage' in card ? card.passage : null;
  });

  constructor() {
    const row = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    // Beside the list only: on a phone the list is out of sight, and waits as it was left.
    afterRenderEffect(() => {
      if (this.chosen()) row.firstElementChild?.scrollIntoView({ block: 'nearest' });
    });
  }
}
