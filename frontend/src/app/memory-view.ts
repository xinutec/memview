import { Component, ElementRef, computed, inject, input, signal } from '@angular/core';
import { DatePipe } from '@angular/common';
import { HttpErrorResponse } from '@angular/common/http';
import { takeUntilDestroyed, toObservable } from '@angular/core/rxjs-interop';
import { MatChipsModule } from '@angular/material/chips';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { RouterLink } from '@angular/router';
import { scaffoldTitle } from '@xinutec/ui-scaffold';
import { catchError, of, switchMap } from 'rxjs';

import { ContentNav } from './content-nav';
import { MemoryRow } from './memory-row';
import { MemviewApi } from './memview-api';
import { Card, MemoryPage } from './models';
import { Readers } from './readers';

/** One memory: what it says first, then who reads it, what it is connected to, and its text. */
@Component({
  selector: 'app-memory-view',
  templateUrl: './memory-view.html',
  styleUrl: './memory-view.scss',
  imports: [
    ContentNav,
    DatePipe,
    MatChipsModule,
    MatProgressBarModule,
    MemoryRow,
    Readers,
    RouterLink,
  ],
})
export class MemoryView {
  private api = inject(MemviewApi);
  private host = inject<ElementRef<HTMLElement>>(ElementRef);

  /** Route param (:name), bound via withComponentInputBinding. */
  readonly name = input.required<string>();

  readonly page = signal<MemoryPage | null>(null);
  readonly missing = signal(false);
  readonly loading = signal(true);
  /**
   * The page did not load. Only a 404 means the memory is not there, and
   * the difference is load-bearing here: `missing` renders "there is no memory of
   * this name", which on a 500 is a false claim about one that exists.
   */
  readonly failed = signal(false);

  /** What it is connected to, by subject: the one with most first. */
  protected readonly near = computed(() => {
    const by = new Map<string, Card[]>();
    for (const card of this.page()?.near ?? []) {
      by.set(card.subject, [...(by.get(card.subject) ?? []), card]);
    }
    return [...by]
      .map(([subject, memories]) => ({ subject, memories }))
      .sort((a, b) => b.memories.length - a.memories.length);
  });
  /** The subject whose connected memories are listed, if one was tapped. */
  protected readonly picked = signal<string | undefined>(undefined);
  protected readonly opened = computed(
    () => this.near().find((group) => group.subject === this.picked())?.memories ?? [],
  );

  constructor() {
    // Its title is the page's own heading, and too long for the bar.
    scaffoldTitle(() => 'memory');
    toObservable(this.name)
      .pipe(
        switchMap((n) => {
          this.loading.set(true);
          this.failed.set(false);
          return this.api.memory(n).pipe(
            catchError((err: unknown) => {
              this.failed.set(!(err instanceof HttpErrorResponse) || err.status !== 404);
              return of(null);
            }),
          );
        }),
        takeUntilDestroyed(),
      )
      .subscribe((page) => {
        this.page.set(page);
        this.picked.set(undefined);
        this.missing.set(page === null && !this.failed());
        this.loading.set(false);
        // One memory leads to another in the same view: the next starts at its top.
        this.host.nativeElement.scrollTop = 0;
      });
  }
}
