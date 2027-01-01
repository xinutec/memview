import {
  Component,
  ElementRef,
  afterRenderEffect,
  computed,
  inject,
  input,
  signal,
} from '@angular/core';
import { HttpErrorResponse } from '@angular/common/http';
import { takeUntilDestroyed, toObservable } from '@angular/core/rxjs-interop';
import { MatButtonModule } from '@angular/material/button';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { RouterLink } from '@angular/router';
import { catchError, of, switchMap } from 'rxjs';

import { MemoryRow } from './memory-row';
import { MemviewApi } from './memview-api';
import { SubjectPage } from './models';

/** What each type of memory holds, in the order a reader wants them. */
const TYPES: readonly (readonly [string, string])[] = [
  ['user', 'About you'],
  ['project', 'What it is and where it stands'],
  ['feedback', 'How you want it done'],
  ['reference', 'How things work'],
];

/** How many memories of a type are listed before the rest is asked for. */
const FEW = 8;

/** Everything known about one subject: its memories by type, most read first. */
@Component({
  selector: 'app-subject-view',
  templateUrl: './subject-view.html',
  styleUrl: './subject-view.scss',
  imports: [MatButtonModule, MatProgressBarModule, MemoryRow, RouterLink],
})
export class SubjectView {
  private api = inject(MemviewApi);

  readonly subject = input.required<string>();
  /** The memory on view beside the list, if one is. */
  readonly chosen = input<string>();
  /** Whether it says its own name: on a phone the bar does. */
  readonly titled = input(false);

  readonly page = signal<SubjectPage | null>(null);
  /** Why there is nothing to show; a server that did not answer says nothing about the subject. */
  readonly failed = signal('');
  /** The types whose whole list was asked for. */
  private readonly whole = signal<ReadonlySet<string>>(new Set());

  /** The three sessions that read most of it, in a sentence. */
  protected readonly mostly = computed(() =>
    new Intl.ListFormat('en-GB').format(
      (this.page()?.readers ?? []).slice(0, 3).map((by) => by.session),
    ),
  );

  protected readonly groups = computed(() =>
    TYPES.flatMap(([mtype, heading]) => {
      const all = (this.page()?.memories ?? []).filter((card) => card.mtype === mtype);
      if (!all.length) return [];
      // One row behind a button is the button's height saved and a tap spent; the
      // memory on view is never behind one.
      const at = all.findIndex((card) => card.name === this.chosen());
      const whole = this.whole().has(mtype) || all.length <= FEW + 1 || at >= FEW;
      const shown = whole ? all : all.slice(0, FEW);
      return [{ mtype, heading, shown, hidden: all.length - shown.length }];
    }),
  );

  constructor() {
    toObservable(this.subject)
      .pipe(
        switchMap((subject) => {
          this.page.set(null);
          this.failed.set('');
          this.whole.set(new Set());
          return this.api.subject(subject).pipe(
            catchError((err: unknown) => {
              this.failed.set(
                err instanceof HttpErrorResponse && err.status === 404
                  ? 'Nothing is known under this name.'
                  : "This didn't load: the server didn't answer.",
              );
              return of(null);
            }),
          );
        }),
        takeUntilDestroyed(),
      )
      .subscribe((page) => this.page.set(page));
    const host = inject<ElementRef<HTMLElement>>(ElementRef).nativeElement;
    afterRenderEffect(() => {
      // Beside it only: on a phone the list is out of sight, and waits as it was left.
      if (this.titled() && this.page() && this.chosen()) {
        host.querySelector('[aria-current]')?.scrollIntoView({ block: 'nearest' });
      }
    });
  }

  protected open(mtype: string): void {
    this.whole.update((open) => new Set([...open, mtype]));
  }
}
