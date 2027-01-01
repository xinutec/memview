import { Component, computed, inject, input, linkedSignal, viewChild } from '@angular/core';
import { BreakpointObserver } from '@angular/cdk/layout';
import { toSignal } from '@angular/core/rxjs-interop';
import { scaffoldTitle } from '@xinutec/ui-scaffold';
import { map } from 'rxjs';

import { HomeView } from './home-view';
import { MemoryView } from './memory-view';
import { SearchView } from './search-view';
import { SessionView } from './session-view';
import { SubjectView } from './subject-view';

/** From these widths on, two and three of the columns fit beside each other. */
const TWO = '(min-width: 700px)';
const THREE = '(min-width: 1200px)';

/** A list of memories: everything on one subject, what one session reads, or what a search found. */
interface Listed {
  subject?: string;
  session?: string;
  q?: string;
}

/**
 * The map, a list of memories and a memory: each leads to the next, and as many as
 * fit stand side by side. A phone shows the last of them.
 *
 * One screen for all of their addresses, so that going back to a list finds it where
 * it was left: a column that is not on view is hidden and kept.
 */
@Component({
  selector: 'app-library',
  templateUrl: './library.html',
  styleUrl: './library.scss',
  imports: [HomeView, MemoryView, SearchView, SessionView, SubjectView],
  host: { '[attr.data-columns]': 'shown().length' },
})
export class Library {
  /** Route param of `s/:subject`. */
  readonly subject = input<string>();
  /** Route param of `by/:session`, and query param of a memory opened from its list. */
  readonly session = input<string>();
  /** Query param of `search`, and of a memory opened from its results. */
  readonly q = input<string>();
  /** Route param of `m/:name`. */
  readonly name = input<string>();

  protected readonly columns = toSignal(
    inject(BreakpointObserver)
      .observe([TWO, THREE])
      .pipe(map(({ breakpoints }) => (breakpoints[THREE] ? 3 : breakpoints[TWO] ? 2 : 1))),
    { requireSync: true },
  );
  private readonly reading = viewChild(MemoryView);

  /**
   * The list that stands there: the one in the address, or beside a memory the one
   * of its subject. Kept while neither says, as a memory is loading; on a phone the
   * list stays what it was, to go back to.
   */
  protected readonly listed = linkedSignal<Listed | undefined, Listed | undefined>({
    source: () => {
      const [session, q] = [this.session(), this.q()];
      if (session) return { session };
      if (q) return { q };
      const beside = this.columns() > 1 ? this.reading()?.page()?.subject : undefined;
      const subject = this.subject() ?? beside;
      return subject ? { subject } : undefined;
    },
    computation: (now, was) => now ?? was?.value,
  });

  /** The columns on view: the last ones that fit. */
  protected readonly shown = computed(() => {
    const open = this.name()
      ? ['home', 'list', 'memory']
      : this.subject() || this.session() || this.q()
        ? ['home', 'list']
        : ['home'];
    return open.slice(-this.columns());
  });
  /** Made when it is first on view, and kept: a phone that opens a memory needs no map. */
  protected readonly home = linkedSignal<boolean, boolean>({
    source: () => this.shown().includes('home'),
    computation: (now, was) => now || !!was?.value,
  });

  constructor() {
    // Columns say what they are; on a phone the bar does.
    scaffoldTitle(() => {
      const session = this.session();
      const list = session ? `What ${session} reads` : this.q() ? 'Search' : this.subject();
      return list && !this.name() && this.columns() === 1 ? list : 'memory';
    });
  }
}
