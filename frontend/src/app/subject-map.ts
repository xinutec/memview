import { Component, DestroyRef, ElementRef, computed, inject, input, signal } from '@angular/core';
import { RouterLink } from '@angular/router';

import { type Placed, draw } from './map-layout';
import { SubjectDot, Tie } from './models';

/** What each kind of subject is called, in the order the legend has them. */
const KINDS: readonly (readonly [string, string])[] = [
  ['project', 'projects'],
  ['work', 'how we work'],
  ['tools', 'how tools behave'],
  ['you', 'you'],
];

/** Every subject as a circle: the bigger, the more is known; a line to what it is closest to. */
@Component({
  selector: 'app-subject-map',
  templateUrl: './subject-map.html',
  styleUrl: './subject-map.scss',
  imports: [RouterLink],
})
export class SubjectMap {
  readonly subjects = input.required<readonly SubjectDot[]>();
  readonly ties = input.required<readonly Tie[]>();
  /** The subject on view beside the map, if one is. */
  readonly chosen = input<string>();

  protected readonly width = signal(0);
  protected readonly picture = computed(() =>
    this.width() ? draw(this.subjects(), this.ties(), this.width()) : { height: 0, subjects: [] },
  );
  /** The ties to draw: each subject's closest, and every one of the chosen. */
  protected readonly lines = computed(() => {
    const at = new Map(this.picture().subjects.map((s) => [s.name, s]));
    const chosen = this.chosen();
    return this.ties().flatMap((tie) => {
      const [a, b] = [at.get(tie.a), at.get(tie.b)];
      const own = chosen !== undefined && (tie.a === chosen || tie.b === chosen);
      return a && b && (own || tie.closest)
        ? [{ own, path: bend(a, b), width: Math.min(7, 1.1 * Math.sqrt(tie.links)) }]
        : [];
    });
  });
  protected readonly kinds = computed(() => {
    const here = new Set(this.subjects().map((s) => s.kind));
    return KINDS.filter(([kind]) => here.has(kind));
  });

  constructor() {
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    // A hidden column has no width, and keeps the picture it had.
    const watch = new ResizeObserver(() => {
      if (host.clientWidth) this.width.set(host.clientWidth);
    });
    watch.observe(host);
    inject(DestroyRef).onDestroy(() => watch.disconnect());
  }
}

/** A line between two circles, bent a little so that two along one way stay apart. */
function bend(a: Placed, b: Placed): string {
  const [dx, dy] = [(b.x - a.x) * 0.12, (b.y - a.y) * 0.12];
  const [x, y] = [(a.x + b.x) / 2 - dy, (a.y + b.y) / 2 + dx];
  return `M${a.x} ${a.y}Q${x} ${y} ${b.x} ${b.y}`;
}
