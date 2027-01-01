import { Component, input } from '@angular/core';
import { RouterLink } from '@angular/router';

import { Card } from './models';

/** One memory in a list: what it is called, what it says, how much it is read. */
@Component({
  selector: 'app-memory-row',
  imports: [RouterLink],
  templateUrl: './memory-row.html',
  styleUrl: './memory-row.scss',
})
export class MemoryRow {
  readonly card = input.required<Card>();
  /** Whether the list mixes subjects, so that a row says its own. */
  readonly withSubject = input(false);
}
