import { Component, effect, inject, input, signal } from '@angular/core';
import { DatePipe } from '@angular/common';
import { FormsModule } from '@angular/forms';
import { MatFormFieldModule } from '@angular/material/form-field';
import { MatIconModule } from '@angular/material/icon';
import { MatInputModule } from '@angular/material/input';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Router } from '@angular/router';

import { MemoryRow } from './memory-row';
import { MemviewApi } from './memview-api';
import { FrontPage } from './models';
import { Readers } from './readers';
import { SubjectMap } from './subject-map';

/** Everything that is known, on one page: the map of subjects, what is new, who reads most. */
@Component({
  selector: 'app-home-view',
  templateUrl: './home-view.html',
  styleUrl: './home-view.scss',
  imports: [
    DatePipe,
    FormsModule,
    MatFormFieldModule,
    MatIconModule,
    MatInputModule,
    MatProgressBarModule,
    MemoryRow,
    Readers,
    SubjectMap,
  ],
})
export class HomeView {
  private readonly api = inject(MemviewApi);
  private readonly router = inject(Router);

  /** The subject on view beside it, if one is. */
  readonly chosen = input<string>();
  /** Whether it is on view: it is kept while it is not, and read again when it is. */
  readonly shown = input(true);

  protected readonly page = signal<FrontPage | null>(null);
  protected readonly failed = signal(false);
  protected readonly query = signal('');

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

  protected search(): void {
    const q = this.query().trim();
    if (q) void this.router.navigate(['/search'], { queryParams: { q } });
  }
}
