import { Component, computed, inject, input, output, signal } from '@angular/core';
import { firstValueFrom } from 'rxjs';
import { MatButtonModule } from '@angular/material/button';
import { MatIconModule } from '@angular/material/icon';
import { RouterLink } from '@angular/router';

import { AskCard } from './ask-card';
import { ConsoleApi } from './console-api';
import { Clock } from './clock';
import { CodeCopy } from './code-copy';
import { Coloured } from './coloured';
import { told } from './errors';
import { Folding } from './folding';
import { Lasted } from './lasted';
import { type Asked, type Change, type ToolCall, type Entry, pending } from './models';
import { fetchedAt, thumbnailAt } from './picture';
import { PICTURE, Rendered } from './rendered';

/**
 * One line of the transcript. An `<li>` so the list stays a list; the class is
 * what it is drawn as, which for a tool call awaiting permission is the ask.
 */
@Component({
  selector: 'li[app-entry]',
  templateUrl: './entry-row.html',
  styleUrl: './entry-row.scss',
  host: { '[class]': 'drawn()', class: 'entry' },
  imports: [
    AskCard,
    Clock,
    CodeCopy,
    Coloured,
    Lasted,
    MatButtonModule,
    MatIconModule,
    Rendered,
    RouterLink,
  ],
})
export class EntryRow {
  readonly entry = input.required<Entry>();
  readonly folding = input.required<Folding>();
  /** A clock the parent ticks while something is running. */
  readonly now = input(0);
  /** The picture currently shown full size, by name. */
  readonly full = input<string | undefined>(undefined);
  readonly pictureAt = input.required<(name: string) => string>();
  /** Who a prompt came from, as its row says. */
  readonly asker = input('you');

  readonly parse = output<ToolCall>();
  readonly diff = output<Change>();
  readonly enlarge = output<string>();
  /** A message not yet read, to be taken back into the composer. */
  readonly takeBack = output<Asked>();

  private readonly api = inject(ConsoleApi);

  /** Why the picture could not be drawn, in the runner's words, once it failed. */
  protected readonly unshown = signal<string | undefined>(undefined);

  protected readonly drawn = computed(() => (pending(this.entry()) ? 'ask' : this.entry().kind));
  protected readonly pending = pending;
  protected readonly PICTURE = PICTURE;
  protected readonly fetchedAt = fetchedAt;
  protected readonly thumbnailAt = thumbnailAt;

  /** The image says only that it failed; the runner says why. */
  protected async explain(path: string): Promise<void> {
    try {
      await firstValueFrom(this.api.elsewhere(path, true));
    } catch (err: unknown) {
      this.unshown.set(await told(err));
    }
  }

  protected runningFor(entry: ToolCall): number | undefined {
    if (entry.unrecorded || entry.at === undefined) return undefined;
    return this.now() - entry.at;
  }

  /** The command a `Bash` call runs, which its sheet reads. */
  protected command(entry: ToolCall): string | undefined {
    return entry.does?.kind === 'bash' ? entry.does.command : undefined;
  }
}
