import { Component, computed, input, linkedSignal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { Params } from '@angular/router';

import { MemoryRow } from './memory-row';
import { Card, Hit } from './models';

/** Memories as a list: as many as are looked through at once, and the rest when asked for. */
@Component({
  selector: 'app-memory-list',
  imports: [MatButtonModule, MemoryRow],
  templateUrl: './memory-list.html',
  styleUrl: './memory-list.scss',
})
export class MemoryList {
  readonly cards = input.required<readonly (Card | Hit)[]>();
  readonly few = input(20);
  /** Whether the list mixes subjects, so that a row says its own. */
  readonly withSubject = input(false);
  /** The memory on view beside the list, if one is. */
  readonly chosen = input<string>();
  /** What list this is, for the address of a memory opened from it. */
  readonly from = input<Params>();

  /** Asked for anew with every list. */
  protected readonly all = linkedSignal({ source: this.cards, computation: () => false });

  protected readonly shown = computed(() => {
    const cards = this.cards();
    const few = this.few();
    // One row behind a button is the button's height saved and a tap spent; the
    // memory on view is never behind one.
    const whole =
      this.all() ||
      cards.length <= few + 1 ||
      cards.findIndex((card) => card.name === this.chosen()) >= few;
    return whole ? cards : cards.slice(0, few);
  });
}
