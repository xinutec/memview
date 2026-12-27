import type { Act, Changed, Checked, Done, Ran, Timed, ToolCall } from './models';
import { change } from './session-store';
import { type Block, fold } from './transcript';

/** `1 file`, `2 files`. */
export function many(count: number, thing: string): string {
  return `${count} ${thing}${count === 1 ? '' : 's'}`;
}

/** How many of a list are named before the rest are only counted. */
const NAMED = 3;
/** The longest thing a row has room to name, in characters. */
const SHORT = 24;

/**
 * What was done for a message, in the words its row has room for: `12 files · 8
 * checks passing · committed, pushed memview`. Empty when it only looked at things.
 */
export function inShort(did: Done): string {
  const files = kept(did.changed).length;
  const stands = standings(did.checked).map((one) => one.stand);
  const passing = stands.filter((stand) => stand === 'passed').length;
  const failing = stands.filter((stand) => stand === 'failed').length;
  const checks = [
    passing && `${many(passing, 'check')} passing`,
    failing && `${passing ? failing : many(failing, 'check')} failing`,
  ];
  const acts = byWeight(did.outside).filter((act) => act.calls.length > act.failed);
  const named = [...(did.commits.length ? ['committed'] : []), ...acts.map(briefly)];
  const more = named.length - NAMED;
  return [
    files && many(files, 'file'),
    checks.filter(Boolean).join(', '),
    [...named.slice(0, NAMED), ...(more > 0 ? [`${more} more`] : [])].join(', '),
  ]
    .filter(Boolean)
    .join(' · ');
}

/** Pushes before the rest, and what a finger does to a screen after it. */
export function byWeight(acts: readonly Act[]): Act[] {
  const weight = ({ did }: Act): number => {
    if (/^(Force-p|P)ushed/.test(did)) return 0;
    return /^(Tapped|Swiped|Typed|Pressed|Opened|Stopped a process)/.test(did) ? 2 : 1;
  };
  return [...acts].sort((a, b) => weight(a) - weight(b));
}

/** An act within a line: `deployed music`, `pushed health and home`, `restarted recall +2`. */
function briefly(act: Act): string {
  const did = act.did.charAt(0).toLowerCase() + act.did.slice(1);
  const [on = '', ...more] = act.on;
  const both = `${on} and ${more[0] ?? ''}`;
  if (more.length === 1 && both.length <= SHORT) return said(did, both);
  if (on === '' || on.length > SHORT) return said(did, act.at);
  return said(did, on, more.length ? `+${more.length}` : '');
}

/** What tells an act from the others, as the runner spells it: `Act::key`. */
export function actKey(act: Act): string {
  return said(act.did, act.at);
}

/** Words with a space between them, without those that are not there. */
export function said(...words: readonly (string | undefined)[]): string {
  return words.filter(Boolean).join(' ');
}

/**
 * The blocks, with what each message came to where the work on it ends: above the
 * next message, or below everything. There and not under the message itself, which
 * a long piece of work leaves many screens above the end.
 */
export function summed(blocks: readonly Block[], done: ReadonlyMap<string, Done>): Block[] {
  const line = (message: string | undefined): Block[] => {
    const did = message === undefined ? undefined : done.get(message);
    const words = did ? inShort(did) : '';
    return did && words ? [{ kind: 'done', key: `done-${did.message}`, at: did.at, words }] : [];
  };
  const ids = blocks.map(messageOf);
  const [first] = [...done.values()].sort((a, b) => a.at - b.at);
  // The blocks can begin in the middle of the work on a message no page read holds.
  let message = ids.includes(first?.message) ? undefined : first?.message;
  const out: Block[] = [];
  for (const [nth, block] of blocks.entries()) {
    const id = ids[nth];
    if (id !== undefined) {
      // Above the line for a new day, which is the next message's.
      const last = out.at(-1);
      const turned = last?.kind === 'one' && last.entry.kind === 'day' ? 1 : 0;
      out.splice(out.length - turned, 0, ...line(message));
      message = id;
    }
    out.push(block);
  }
  return [...out, ...line(message)];
}

/** The id of the message a block is, if it is one: a slash command has none. */
function messageOf(block: Block): string | undefined {
  if (block.kind !== 'one') return undefined;
  const { entry } = block;
  return entry.kind === 'asked' || entry.kind === 'shown' ? entry.id : undefined;
}

/** The files worth counting: one in no repository is a script written to be thrown away. */
export function kept(files: readonly Changed[]): Changed[] {
  return files.filter((file) => file.repo !== undefined);
}

/** A file's name, and where it is: in its repository, or by its whole path. */
export function placed(file: Changed): { name: string; folder: string } {
  const name = file.path.split('/').at(-1) ?? file.path;
  const whole = file.within === undefined ? file.path : `${file.repo ?? ''}/${file.within}`;
  return { name, folder: whole.slice(0, -name.length - 1) };
}

/**
 * The files by repository, the one with the most of them first, and in it the
 * largest changes; what nobody could follow after those; and what is in no
 * repository, a script written to be thrown away, last.
 */
export function byRepository(files: readonly Changed[]): Changed[] {
  const count = (file: Changed): number => files.filter((one) => one.repo === file.repo).length;
  const size = (file: Changed): number => file.added + file.removed;
  const last = (here: boolean): number => (here ? 1 : 0);
  return [...files].sort(
    (a, b) =>
      last(a.repo === undefined) - last(b.repo === undefined) ||
      count(b) - count(a) ||
      (a.repo ?? '').localeCompare(b.repo ?? '') ||
      last(!a.calls.length) - last(!b.calls.length) ||
      size(b) - size(a),
  );
}

/**
 * How a check stands: by its last run, whatever the ones before it said; or, if
 * that failed, by the commit gate, where it has passed since.
 */
export type Stand = 'failed' | 'passed' | 'unread';

export interface Standing {
  readonly check: Checked;
  readonly stand: Stand;
  readonly says: string;
}

/** What tells a check from the others, as the runner spells it: `Checked::key`. */
export function keyOf(check: Checked): string {
  return `${check.repo ?? ''}:${check.name}`;
}

/** Each check in a sentence, what failed first and what nothing is known of last. */
export function standings(checks: readonly Checked[]): Standing[] {
  const order: readonly Stand[] = ['failed', 'passed', 'unread'];
  return checks
    .map((check) => {
      const ok = check.runs.at(-1)?.ok;
      const stand: Stand = ok === undefined ? 'unread' : ok || check.gated ? 'passed' : 'failed';
      return { check, stand, says: saying(check, stand) };
    })
    .sort((a, b) => order.indexOf(a.stand) - order.indexOf(b.stand));
}

/** What one run answered. */
export function words(run: Ran): string {
  if (run.ok === undefined) return 'result not read';
  return run.says ?? (run.ok ? 'passed' : 'failed');
}

function saying(check: Checked, stand: Stand): string {
  const known = check.runs.filter((run) => run.ok !== undefined);
  const last = known.at(-1);
  if (stand === 'unread' || !last) {
    return last ? `last result not read; before that, ${words(last)}` : 'result not read';
  }
  if (check.gated) return `${words(last)}, then the commit gate passed`;
  const before = known.slice(0, -1).filter((run) => !run.ok).length;
  return stand === 'passed' && before ? `${words(last)}, after ${before} failed` : words(last);
}

/** The calls of what was told, as the transcript draws them, by id. */
export function callsOf(events: readonly Timed[]): Map<string, ToolCall> {
  const calls = new Map<string, ToolCall>();
  for (const entry of events.reduce(fold, [])) {
    if (entry.kind === 'tool' && entry.call) calls.set(entry.call, entry);
  }
  for (const event of events) {
    const call = event.kind === 'edited' ? calls.get(event.call) : undefined;
    if (call && event.kind === 'edited') {
      calls.set(event.call, { ...call, hunks: event.hunks.map(change) });
    }
  }
  return calls;
}
