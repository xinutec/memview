import { Component, computed, inject, input } from '@angular/core';
import { DatePipe } from '@angular/common';
import { rxResource } from '@angular/core/rxjs-interop';
import { MatProgressBarModule } from '@angular/material/progress-bar';

import { MemoryList } from './memory-list';
import { MemviewApi, unanswered } from './memview-api';
import { Names } from './names';

/** What one session reads: what most of it is about, and the memories, most read first. */
@Component({
  selector: 'app-session-view',
  templateUrl: './session-view.html',
  styleUrl: './subject-view.scss',
  imports: [DatePipe, MatProgressBarModule, MemoryList, Names],
})
export class SessionView {
  private readonly api = inject(MemviewApi);

  readonly session = input.required<string>();
  /** The memory on view beside the list, if one is. */
  readonly chosen = input<string>();
  /** Whether it says its own name: on a phone the bar does. */
  readonly titled = input(false);

  protected readonly page = rxResource({
    params: this.session,
    stream: ({ params }) => this.api.session(params),
  });
  protected readonly unanswered = computed(() => unanswered(this.page.error()));

  /** The three subjects it reads most about. */
  protected readonly about = computed(() => {
    const reads = new Map<string, number>();
    for (const card of this.page.value()?.memories ?? []) {
      reads.set(card.subject, (reads.get(card.subject) ?? 0) + card.reads);
    }
    return [...reads]
      .sort((a, b) => b[1] - a[1])
      .slice(0, 3)
      .map(([subject]) => subject);
  });

  protected readonly worksIn = computed(() =>
    new Intl.ListFormat('en-GB').format(this.page.value()?.works_in ?? []),
  );
}
