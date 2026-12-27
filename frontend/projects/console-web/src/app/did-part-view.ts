import { Component, computed, inject, input, numberAttribute } from '@angular/core';
import { MatProgressBarModule } from '@angular/material/progress-bar';
import { Sheets, scaffoldTitle } from '@xinutec/ui-scaffold';

import { ConsoleApi } from './console-api';
import { actKey, callsOf, keyOf, many, placed, standings, words } from './did';
import { toldOf } from './did-told';
import { DiffSheet } from './diff-sheet';
import { DiffView } from './diff-view';
import { EntryRow } from './entry-row';
import { Folding } from './folding';
import type { Change, Done, Row, ToolCall } from './models';
import { openCommand } from './command-sheet';
import { change } from './session-store';

/** What the bar says of each part; the page's own heading says which thing of it. */
const TITLES: Readonly<Record<string, string | undefined>> = {
  changed: 'Changed',
  checked: 'Checked',
  commits: 'Committed',
  outside: 'Outside the files',
};

/** One thing that was done: what it came to, and the calls it was done in. */
interface Part {
  readonly title: string;
  readonly about: string;
  /** A file's whole change. */
  readonly changes: readonly Change[];
  readonly calls: readonly string[];
  /** What a check answered in each call. */
  readonly said?: ReadonlyMap<string, string>;
}

/**
 * One row of [[DidView]]: a file with its whole change, a check with each of its
 * runs, a commit or an act, and the calls behind it as the transcript draws them.
 */
@Component({
  selector: 'app-did-part-view',
  templateUrl: './did-part-view.html',
  styleUrl: './did-part-view.scss',
  imports: [DiffView, EntryRow, MatProgressBarModule],
})
export class DidPartView {
  readonly id = input.required<string>();
  readonly at = input.required({ transform: numberAttribute });
  /** Which of a [[Done]]'s lists. */
  readonly part = input.required<string>();
  /** Which of its rows, from the address: a file's path, [[keyOf]] a check, … */
  readonly key = input<string>();

  private readonly api = inject(ConsoleApi);
  private readonly sheets = inject(Sheets);
  private readonly row = computed((): Row => ({ part: this.part(), key: this.key() ?? '' }));
  private readonly read = toldOf(this.id, this.at, this.row);
  protected readonly trouble = this.read.trouble;
  protected readonly folding = new Folding();
  protected readonly pictureAt = (name: string): string => this.api.pictureAt(this.id(), name);

  protected readonly waiting = computed(() => this.read.events() === undefined);
  protected readonly shown = computed(() => {
    const did = this.read.did();
    return did && partOf(did, this.row());
  });
  protected readonly calls = computed(() => {
    const known = callsOf(this.read.events() ?? []);
    const part = this.shown();
    return [...new Set(part?.calls)].flatMap((id) => {
      const call = known.get(id);
      return call ? [{ call, said: part?.said?.get(id) }] : [];
    });
  });

  constructor() {
    scaffoldTitle(() => TITLES[this.part()] ?? 'what was done');
  }

  protected parse(call: ToolCall): void {
    openCommand(this.sheets, this.id(), call);
  }

  protected diff(change: Change): void {
    this.sheets.open(DiffSheet, { data: change, panelClass: 'session-sheet' });
  }
}

/** One row of one list, in words; nothing for a row there is not. */
function partOf(did: Done, { part, key }: Row): Part | undefined {
  switch (part) {
    case 'changed': {
      const file = did.changed.find((file) => file.path === key);
      if (!file) return undefined;
      const { name, folder } = placed(file);
      const count = `+${file.added} −${file.removed}`;
      return {
        title: name,
        about: file.calls.length
          ? `${folder} · ${count} in ${many(file.calls.length, 'call')}`
          : `${folder} · ${count} by the commit, in a step it could not follow`,
        changes: (file.hunks ?? []).map(change),
        calls: file.calls,
      };
    }
    case 'checked': {
      const [check] = standings(did.checked.filter((check) => keyOf(check) === key));
      if (!check) return undefined;
      const said = new Map<string, string>();
      // One call can run it several times over: what it answered of them.
      for (const { call } of check.check.runs) {
        const runs = check.check.runs.filter((run) => run.call === call);
        const known = runs.filter((run) => run.ok !== undefined);
        said.set(call, (known.length ? known : runs.slice(0, 1)).map(words).join(', '));
      }
      const calls = [...said.keys()];
      const about = [check.check.repo, check.says].filter(Boolean).join(' · ');
      return { title: check.check.name, about, changes: [], calls, said };
    }
    case 'commits': {
      const commit = did.commits.find((commit) => commit.sha === key);
      return (
        commit && {
          title: commit.subject,
          about: `${commit.sha} · ${commit.repo} · ${many(commit.files, 'file')}`,
          changes: [],
          calls: [commit.call],
        }
      );
    }
    case 'outside': {
      const act = did.outside.find((act) => actKey(act) === key);
      return act && { title: key, about: act.on.join(', '), changes: [], calls: act.calls };
    }
    default:
      return undefined;
  }
}
