import { Component, computed, inject, input } from '@angular/core';
import { rxResource } from '@angular/core/rxjs-interop';
import { MatProgressBarModule } from '@angular/material/progress-bar';

import { MemoryList } from './memory-list';
import { MemviewApi, unanswered } from './memview-api';
import { Names } from './names';

/** What each type of memory holds, in the order a reader wants them. */
const TYPES: readonly (readonly [string, string])[] = [
  ['user', 'About you'],
  ['project', 'What it is and where it stands'],
  ['feedback', 'How you want it done'],
  ['reference', 'How things work'],
];

/** Everything known about one subject: its memories by type, most read first. */
@Component({
  selector: 'app-subject-view',
  templateUrl: './subject-view.html',
  styleUrl: './subject-view.scss',
  imports: [MatProgressBarModule, MemoryList, Names],
})
export class SubjectView {
  private readonly api = inject(MemviewApi);

  readonly subject = input.required<string>();
  /** The memory on view beside the list, if one is. */
  readonly chosen = input<string>();
  /** Whether it says its own name: on a phone the bar does. */
  readonly titled = input(false);

  protected readonly page = rxResource({
    params: this.subject,
    stream: ({ params }) => this.api.subject(params),
  });
  protected readonly unanswered = computed(() => unanswered(this.page.error()));

  /** The three sessions that read most of it. */
  protected readonly readers = computed(() =>
    (this.page.value()?.readers ?? []).slice(0, 3).map((by) => by.session),
  );
  protected readonly near = computed(() =>
    (this.page.value()?.near ?? []).slice(0, 5).map((near) => near.subject),
  );
  protected readonly groups = computed(() =>
    TYPES.map(([mtype, heading]) => ({
      heading,
      cards: (this.page.value()?.memories ?? []).filter((card) => card.mtype === mtype),
    })).filter((group) => group.cards.length),
  );
}
