import { Component, computed, input, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { RouterLink } from '@angular/router';

import { ReadBy } from './models';

/** How many sessions are listed before the rest is asked for. */
const FEW = 3;

/** Who reads something, most first: a bar each, on one scale, leading to what else they read. */
@Component({
  selector: 'app-readers',
  imports: [MatButtonModule, RouterLink],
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
