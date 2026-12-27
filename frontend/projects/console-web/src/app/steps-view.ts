import { Component, computed, input } from '@angular/core';

import { Coloured } from './coloured';
import type { Cut, Part, Piece, Printed } from './models';
import { PrintedView } from './printed-view';

/** How many lines of what came out stand under a step, and how long one beside it is. */
const SHOWN = 4;
const BESIDE = 16;

/** One or more commands in words, and what came of them. */
interface Step {
  readonly kind: 'step';
  readonly said: readonly (readonly Piece[])[];
  readonly result: string;
  readonly preview: string;
  /** Whether the lines are only likely its own. */
  readonly likely: boolean;
  /** The same as a terminal has it, after the commands that only served it. */
  readonly shell: Printed;
}

/** What the script says itself, or where the steps under it run. */
interface Words {
  readonly kind: 'heading' | 'says' | 'place';
  readonly text: string;
}

function count(all: number, cut: Cut | undefined): string {
  const [end, most] =
    cut === undefined ? [] : 'first' in cut ? ['first', cut.first] : ['last', cut.last];
  const lines = all === 1 ? '1 line' : `${all} lines`;
  return end && all === most ? `${end} ${lines}` : lines;
}

/** What came of a step in a word or two, and the first lines of it. */
function outcome({ by, lines, more, sure }: Part, over: boolean): Pick<Step, 'result' | 'preview'> {
  const all = lines.length + more;
  const only = lines[0]?.trim() ?? '';
  if (!all) {
    const asked = by.some((it) => !it.silent && it.phrase.role === 'asks');
    return { result: over && asked ? 'nothing' : '', preview: '' };
  }
  if (all === 1 && only.length <= BESIDE && sure) return { result: only, preview: '' };
  const from = lines.findIndex((line) => line.trim());
  // Of a long text that was there before, how long it is says enough.
  const shown = all > SHOWN && by.every((it) => it.phrase.reads) ? 0 : SHOWN;
  const cut = by.length === 1 ? by[0]?.phrase.cut : undefined;
  return {
    result: all > shown ? count(all, cut) : '',
    preview: lines.slice(from, from + shown).join('\n'),
  };
}

function rows({ parts, running, gone }: Printed): (Step | Words)[] {
  const rows: (Step | Words)[] = [];
  let serving: Part[] = [];
  let host: string | undefined;
  /** Where the next step runs, while no row has said so: the machine, and the folder. */
  let where: { on?: string; in?: string } = {};
  const push = (row: Step | Words) => {
    const place = [where.on, where.in].filter((it) => it !== undefined).join(', ');
    if (place) rows.push({ kind: 'place', text: place });
    where = {};
    const last = rows.at(-1);
    if (row.kind === 'says' && last?.kind === 'says') {
      rows.splice(-1, 1, { ...row, text: `${last.text}\n${row.text}` });
    } else rows.push(row);
  };
  for (const part of parts) {
    // Some of them here and some there: each says where, and the rest says nothing.
    const mixed = new Set(part.by.map((it) => it.host)).size > 1;
    const there = part.by.at(-1)?.host;
    if (!mixed && there !== host) where = { on: there ? `on ${there}` : 'on this machine again' };
    host = there;
    for (const { phrase } of part.by) {
      if (phrase.role === 'place') where.in = phrase.words.map((it) => it.text).join('');
    }
    const [only, other] = part.by;
    const role = only && !other ? only.phrase.role : undefined;
    // An `echo` alone is there for its words.
    if (role === 'heading' || role === 'says') {
      const text = part.lines.join('\n').replace(/^[\s=#*-]+|[\s=#*-]+$/g, '');
      if (text) push({ kind: role, text });
      serving.push(part);
      continue;
    }
    const steps = part.by.filter((it) => ['asks', 'does'].includes(it.phrase.role));
    if (!steps.length && !part.lines.length) {
      serving.push(part);
      continue;
    }
    push({
      kind: 'step',
      said: (steps.length ? steps : part.by).map(({ phrase, command, host }) => [
        ...(phrase.words.length ? phrase.words : [{ text: command, code: true }]),
        ...(mixed && host ? [{ text: ` on ${host}`, code: false }] : []),
      ]),
      ...outcome(part, !running && !gone),
      likely: !part.sure,
      shell: { parts: [...serving, part], running: false, gone: false, edits: [] },
    });
    serving = [];
  }
  // With nothing under it, it is the last thing said.
  const last = rows.at(-1);
  if (last?.kind === 'heading') rows.splice(-1, 1, { ...last, kind: 'says' });
  return rows;
}

/**
 * What a `Bash` call did, step by step in words, each with what came of it. Behind a
 * tap on one is the command as it ran and all it printed.
 */
@Component({
  selector: 'app-steps',
  templateUrl: './steps-view.html',
  styleUrl: './steps-view.scss',
  imports: [Coloured, PrintedView],
})
export class StepsView {
  readonly printed = input.required<Printed>();
  /** It waits to be allowed: nothing of it ran. */
  readonly waits = input(false);
  protected readonly rows = computed(() => rows(this.printed()));
}
