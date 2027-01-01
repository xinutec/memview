import { Component, inject, signal } from '@angular/core';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { scaffoldTitle } from '@xinutec/ui-scaffold';

import { ContentNav } from './content-nav';
import { MemviewApi } from './memview-api';

/** MEMORY.md as a session is given it at its start, its links leading to the memories. */
@Component({
  selector: 'app-index-view',
  templateUrl: './index-view.html',
  styleUrl: './index-view.scss',
  imports: [ContentNav, MatProgressBarModule],
})
export class IndexView {
  private api = inject(MemviewApi);

  readonly html = signal<string | null>(null);
  /** The index could not be read: never shown as an empty memory. */
  readonly failed = signal(false);

  constructor() {
    scaffoldTitle(() => 'What a session starts with');
    this.api.index().subscribe({
      next: (page) => this.html.set(page.html),
      error: () => this.failed.set(true),
    });
  }
}
