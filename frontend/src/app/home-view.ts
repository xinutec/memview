import { Component, effect, inject, input, signal } from '@angular/core';
import { DatePipe } from '@angular/common';
import { MatProgressBarModule } from '@angular/material/progress-bar';

import { MemoryRow } from './memory-row';
import { MemviewApi } from './memview-api';
import { FrontPage } from './models';
import { Readers } from './readers';
import { SearchBox } from './search-box';
import { SubjectMap } from './subject-map';

/** Everything that is known, on one page: the map of subjects, what is new, who reads most. */
@Component({
  selector: 'app-home-view',
  templateUrl: './home-view.html',
  styleUrl: './home-view.scss',
  imports: [DatePipe, MatProgressBarModule, MemoryRow, Readers, SearchBox, SubjectMap],
})
export class HomeView {
  private readonly api = inject(MemviewApi);

  /** The subject on view beside it, if one is. */
  readonly chosen = input<string>();
  /** What was searched for, when its results are beside it. */
  readonly q = input<string>();
  /** Whether it is on view: it is kept while it is not, and read again when it is. */
  readonly shown = input(true);

  protected readonly page = signal<FrontPage | null>(null);
  protected readonly failed = signal(false);

  constructor() {
    effect(() => {
      if (this.shown()) this.load();
    });
  }

  private load(): void {
    this.api.overview().subscribe({
      next: (page) => {
        this.page.set(page);
        this.failed.set(false);
      },
      error: () => this.failed.set(true),
    });
  }
}
