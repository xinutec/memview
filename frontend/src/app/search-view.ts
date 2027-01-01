import { Component, computed, inject, input } from '@angular/core';
import { rxResource } from '@angular/core/rxjs-interop';
import { MatButtonModule } from '@angular/material/button';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { RouterLink } from '@angular/router';

import { MemoryList } from './memory-list';
import { MemviewApi } from './memview-api';
import { SearchBox } from './search-box';

/** How many of the sessions that work on it are named before the rest is asked for. */
const FEW = 3;

/** What a search finds: the best of the memories, and which sessions work on it. */
@Component({
  selector: 'app-search-view',
  templateUrl: './search-view.html',
  styleUrl: './search-view.scss',
  imports: [MatButtonModule, MatProgressBarModule, MemoryList, RouterLink, SearchBox],
})
export class SearchView {
  private readonly api = inject(MemviewApi);

  readonly q = input.required<string>();
  /** The memory on view beside the list, if one is. */
  readonly chosen = input<string>();
  /** Whether it has the box to ask in: beside the front page, which has one, it need not. */
  readonly boxed = input(true);

  protected readonly found = rxResource({
    params: this.q,
    stream: ({ params }) => this.api.search(params),
  });
  private readonly work = rxResource({
    params: this.q,
    stream: ({ params }) => this.api.work(params),
  });
  /** An extra beside the memories: when it did not come, nothing is said of it. */
  protected readonly workers = computed(() => (this.work.hasValue() ? this.work.value() : []));
  protected readonly names = computed(() => {
    const names = this.workers().map((worker) => worker.name);
    const rest = names.length - FEW;
    return names.slice(0, FEW).join(', ') + (rest > 0 ? ` and ${rest} more` : '');
  });
  /** Both answers, as one that came after the other would push it down the page. */
  protected readonly settled = computed(() => !this.found.isLoading() && !this.work.isLoading());
}
