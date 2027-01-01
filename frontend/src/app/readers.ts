import { Component, computed, input, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';

import { ReadBy } from './models';

/** How many sessions are listed before the rest is asked for. */
const FEW = 5;

/** Who reads something, most first: a bar each, on one scale. */
@Component({
  selector: 'app-readers',
  imports: [MatButtonModule],
  templateUrl: './readers.html',
  styleUrl: './readers.scss',
})
export class Readers {
  readonly readers = input.required<readonly ReadBy[]>();

  protected readonly all = signal(false);
  protected readonly shown = computed(() =>
    this.all() || this.readers().length <= FEW + 1 ? this.readers() : this.readers().slice(0, FEW),
  );
  /** What a whole bar stands for. Not less than ten: one read is not a lot of reading. */
  protected readonly most = computed(() => Math.max(10, this.readers()[0]?.reads ?? 0));
}
