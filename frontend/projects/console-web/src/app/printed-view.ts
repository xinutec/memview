import { Component, computed, input, signal } from '@angular/core';
import { MatButtonModule } from '@angular/material/button';

import { Coloured } from './coloured';
import type { Printed } from './models';

/** How many rows of a phone one command's lines get, and what fits on a row. */
const ROWS = 12;
const ACROSS = 46;

/**
 * As much of the lines as fits, and how many are left out: none where the rest is only
 * a few, or of the one line that is cut.
 */
function first(lines: readonly string[]): { text: string; left: number } | undefined {
  let rows = 0;
  const fits = lines.findIndex((line) => {
    rows += Math.max(1, Math.ceil(line.length / ACROSS));
    return rows > ROWS;
  });
  if (fits < 0 || (fits > 0 && lines.length - fits < 3)) return undefined;
  if (fits > 0) return { text: lines.slice(0, fits).join('\n'), left: lines.length - fits };
  return { text: `${lines[0]?.slice(0, ROWS * ACROSS)}…`, left: lines.length - 1 };
}

/**
 * What a `Bash` call printed, as a terminal shows it: each command with its lines
 * under it. Commands nothing tells apart stand together over theirs.
 */
@Component({
  selector: 'app-printed',
  templateUrl: './printed-view.html',
  styleUrl: './printed-view.scss',
  imports: [Coloured, MatButtonModule],
})
export class PrintedView {
  readonly printed = input.required<readonly Printed[]>();

  /** The parts drawn whole, by their place. */
  private readonly whole = signal<ReadonlySet<number>>(new Set());

  protected readonly parts = computed(() =>
    this.printed().map((part, at) => {
      const { by, lines, more, sure } = part;
      const only = by.length === 1 ? by[0]?.command : undefined;
      const folded = this.whole().has(at) ? undefined : first(lines);
      return {
        by,
        more,
        // An `echo` is there for its words: a heading over what comes next.
        heading: lines.length === 1 && /^(echo|printf) /.test(only ?? ''),
        text: folded?.text ?? lines.join('\n'),
        rest: folded && (folded.left ? `${folded.left + more} more lines` : 'The whole line'),
        likely: !sure && lines.length > 0,
      };
    }),
  );

  protected readonly likely = computed(() => this.parts().some((part) => part.likely));

  protected unfold(at: number): void {
    this.whole.update((whole) => new Set(whole).add(at));
  }
}
