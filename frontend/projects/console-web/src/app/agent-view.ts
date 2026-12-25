import {
  Component,
  DestroyRef,
  Injector,
  afterNextRender,
  computed,
  effect,
  inject,
  input,
  signal,
  untracked,
  viewChild,
} from '@angular/core';
import { MatButtonModule } from '@angular/material/button';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Sheets, scaffoldTitle } from '@xinutec/ui-scaffold';

import { ConsoleApi } from './console-api';
import { DiffSheet } from './diff-sheet';
import { reason } from './errors';
import { Folding } from './folding';
import { type Change, type Entry, type Timed, type ToolCall } from './models';
import { openCommand } from './parse-sheet';
import { Link } from '@xinutec/ui-scaffold';
import { Roster } from './roster';
import { TranscriptList } from './transcript-list';
import { type Block, blocks, fold } from './transcript';
import { REREAD_MS, going } from './workflow';

/** How close to the end the reader must be for new rows to keep the end in view. */
const NEAR_END_PX = 80;

/**
 * One workflow agent's transcript, read-only: the same rows as a session's, and
 * extended from where it was last read while its run is going.
 */
@Component({
  selector: 'app-agent-view',
  templateUrl: './agent-view.html',
  styleUrl: './agent-view.scss',
  imports: [MatButtonModule, MatProgressBarModule, TranscriptList],
})
export class AgentView {
  readonly id = input.required<string>();
  readonly run = input.required<string>();
  readonly agent = input.required<string>();
  readonly task = input.required<string>();
  readonly label = input<string>();

  private readonly api = inject(ConsoleApi);
  private readonly roster = inject(Roster);
  private readonly link = inject(Link);
  private readonly sheets = inject(Sheets);
  private readonly injector = inject(Injector);

  /** Everything read so far, oldest first, and the cursors on either side. */
  private readonly events = signal<readonly Timed[] | undefined>(undefined);
  private from = 0;
  private to = 0;
  protected readonly more = signal(false);
  protected readonly loading = signal(false);
  protected readonly trouble = signal<string | undefined>(undefined);

  protected readonly entries = computed<Entry[] | undefined>(() =>
    this.events()?.reduce<Entry[]>(fold, []),
  );
  protected readonly blocks = computed<Block[]>(() => blocks(this.entries() ?? []));
  protected readonly folding = new Folding();
  protected readonly pictureAt = (name: string): string => this.api.pictureAt(this.id(), name);

  private readonly list = viewChild(TranscriptList);
  private readonly scroller = computed(() => this.list()?.host);

  constructor() {
    inject(DestroyRef).onDestroy(this.roster.follow());
    scaffoldTitle(() => this.label() ?? this.agent());
    effect(() => {
      const [id, run, agent] = [this.id(), this.run(), this.agent()];
      untracked(() =>
        this.api.agent(id, run, agent).subscribe({
          next: (got) => {
            this.from = got.from;
            this.to = got.to;
            this.more.set(got.from > 0);
            this.events.set(got.events);
            this.trouble.set(undefined);
            this.toEnd();
          },
          error: (wrong: unknown) => this.trouble.set(reason(wrong)),
        }),
      );
    });
    effect((onCleanup) => {
      if (this.events() === undefined) return;
      if (going(this.roster.state(), this.id(), this.task()) === false) {
        untracked(() => this.extend());
        return;
      }
      onCleanup(untracked(() => this.link.repeat(REREAD_MS, () => this.extend())));
    });
  }

  /** What the agent has done since it was last read. */
  private extend(): void {
    this.api.agent(this.id(), this.run(), this.agent(), { after: this.to }).subscribe({
      next: (got) => {
        const box = this.scroller()?.nativeElement;
        const near = !box || box.scrollHeight - box.scrollTop - box.clientHeight < NEAR_END_PX;
        this.to = got.to;
        this.trouble.set(undefined);
        if (!got.events.length) return;
        this.events.update((had) => [...(had ?? []), ...got.events]);
        if (near) this.toEnd();
      },
      error: (wrong: unknown) => this.trouble.set(reason(wrong)),
    });
  }

  protected earlier(): void {
    if (this.loading()) return;
    const box = this.scroller()?.nativeElement;
    const height = box?.scrollHeight ?? 0;
    this.loading.set(true);
    this.api.agent(this.id(), this.run(), this.agent(), { before: this.from }).subscribe({
      next: (got) => {
        this.loading.set(false);
        this.from = got.from;
        this.more.set(got.from > 0);
        this.events.update((had) => [...got.events, ...(had ?? [])]);
        afterNextRender(
          () => {
            if (box) box.scrollTop += box.scrollHeight - height;
          },
          { injector: this.injector },
        );
      },
      error: (wrong: unknown) => {
        this.loading.set(false);
        this.trouble.set(reason(wrong));
      },
    });
  }

  private toEnd(): void {
    afterNextRender(
      () => {
        const box = this.scroller()?.nativeElement;
        if (box) box.scrollTop = box.scrollHeight;
      },
      { injector: this.injector },
    );
  }

  protected diff(change: Change): void {
    this.sheets.open(DiffSheet, { data: change, panelClass: 'session-sheet' });
  }

  protected parse(entry: ToolCall): void {
    // Not in the session's own transcript, where its output would be looked for.
    openCommand(this.sheets, this.id(), { ...entry, call: undefined });
  }
}
