import { Component, input } from '@angular/core';
import { MatIconModule } from '@angular/material/icon';
import { RouterLink } from '@angular/router';

import type { Block } from './transcript';

/** What a message came to, in one line, which opens the page of it: [[DidView]]. */
@Component({
  selector: 'li[app-done]',
  templateUrl: './done-row.html',
  styleUrl: './done-row.scss',
  host: { class: 'entry done' },
  imports: [MatIconModule, RouterLink],
})
export class DoneRow {
  readonly block = input.required<Block & { kind: 'done' }>();
}
