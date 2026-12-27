/**
 * The console's wire types, generated from the Rust definitions — see
 * `scripts/gen-types.sh` — plus the one shape the client builds for itself.
 */

import type { Alternative } from './generated/Alternative';
import type { Assumed } from './generated/Assumed';
import type { Question } from './generated/Question';
import type { Call } from './generated/Call';
import type { Event } from './generated/Event';
import type { Reply } from './generated/Reply';
import type { Launched } from './workflow';
import type { Standing } from './outbox';

export type { Agent } from './generated/Agent';
export type { Call } from './generated/Call';
export type { Called } from './generated/Called';
export type { Conversation } from './generated/Conversation';
export type { CorpusRead } from './generated/CorpusRead';
export type { Decision } from './generated/Decision';
export type { Act } from './generated/Act';
export type { Changed } from './generated/Changed';
export type { Checked } from './generated/Checked';
export type { Commit } from './generated/Commit';
export type { Done } from './generated/Done';
export type { Ran } from './generated/Ran';
export type { Told } from './generated/Told';
export type { Withdrawal } from './generated/Withdrawal';
export type { Waiting } from './generated/Waiting';
export type { Stands } from './generated/Stands';
export type { Returned } from './generated/Returned';
export type { Accepted } from './generated/Accepted';
export type { Unreached } from './generated/Unreached';
export type { Refusal } from './generated/Refusal';
export type { SudoAnswer } from './generated/SudoAnswer';
export type { LoginCode } from './generated/LoginCode';
export type { LoginResult } from './generated/LoginResult';
export type { LoginStarted } from './generated/LoginStarted';
export type { Described } from './generated/Described';
export type { Draft } from './generated/Draft';
export type { Commands } from './generated/Commands';
export type { Effort } from './generated/Effort';
export type { Event } from './generated/Event';
export type { Gist } from './generated/Gist';
export type { Holder } from './generated/Holder';
export type { Landmark } from './generated/Landmark';
export type { Line } from './generated/Line';
export type { Pass } from './generated/Pass';
export type { Mark } from './generated/Mark';
export type { Message } from './generated/Message';
export type { Mode } from './generated/Mode';
export type { ModelChoice } from './generated/ModelChoice';
export type { ModeChange } from './generated/ModeChange';
export type { Overview } from './generated/Overview';
export type { Page } from './generated/Page';
export type { Parsed } from './generated/Parsed';
export type { Part } from './generated/Part';
export type { Piece } from './generated/Piece';
export type { Cut } from './generated/Cut';
export type { Phrase } from './generated/Phrase';
export type { Printed } from './generated/Printed';
export type { Phase } from './generated/Phase';
export type { Assumed } from './generated/Assumed';
export type { Ranked } from './generated/Ranked';
export type { Reach } from './generated/Reach';
export type { Reading } from './generated/Reading';
export type { Renaming } from './generated/Renaming';
export type { Reply } from './generated/Reply';
export type { Run } from './generated/Run';
export type { Scoped } from './generated/Scoped';
export type { Shown } from './generated/Shown';
export type { SlashCommand } from './generated/SlashCommand';
export type { Start } from './generated/Start';
export type { Stretched } from './generated/Stretched';
export type { Summary } from './generated/Summary';
export type { Sweep } from './generated/Sweep';
export type { Status } from './generated/Status';
export type { Task } from './generated/Task';
export type { TaskCount } from './generated/TaskCount';
export type { Timed } from './generated/Timed';
export type { Used } from './generated/Used';
export type { Window } from './generated/Window';

export type Kind = Event['kind'];

/**
 * Every `kind` the runner can send, for narrowing a message at the boundary.
 * Checked both ways against the generated union: a variant added in Rust fails
 * `Unlisted`, a name removed there fails `satisfies`.
 */
export const KINDS = [
  'joined',
  'started',
  'prompt',
  'command',
  'shown',
  'text',
  'context',
  'tool',
  'background',
  'tool_result',
  'edited',
  'diverged',
  'turn',
  'limit',
  'busy',
  'ask',
  'answered',
  'compacted',
  'signed_out',
  'deaf',
  'messages',
  'exited',
  'trouble',
] as const satisfies readonly Kind[];

type Unlisted = Exclude<Kind, (typeof KINDS)[number]>;
const everyKindIsListed: Unlisted extends never ? true : never = true;
void everyKindIsListed;

/** Every kind of call the runner reads a tool's arguments into, checked both ways as [[KINDS]] is. */
export const CALLS = [
  'bash',
  'edit',
  'question',
  'workflow',
  'other',
] as const satisfies readonly Call['kind'][];

type UnlistedCall = Exclude<Call['kind'], (typeof CALLS)[number]>;
const everyCallIsListed: UnlistedCall extends never ? true : never = true;
void everyCallIsListed;

/** One row of a [[Done]]: the list it is in, and what it is there — see `did::Row`. */
export interface Row {
  readonly part: string;
  readonly key: string;
}

/** One line of the transcript as drawn: what the fold makes of the events. */
export type Entry = Said | Asked | Sent | ToolCall | Asking | Noted;

interface Stamped {
  /** Epoch milliseconds, when the transcript says. */
  at?: number;
}

/** The model speaking; consecutive deltas are one entry. */
export interface Said extends Stamped {
  kind: 'said';
  text: string;
}

/** Something the person said or ran. */
export interface Asked extends Stamped {
  kind: 'asked';
  text: string;
  /** The id its client gave it, by which it is taken back while not yet read. */
  id?: string;
  /**
   * Not yet read and not yet in the conversation: this phone's, or held for the
   * turn's end. How it stands, for the line under it — see [[Outbox]].
   */
  waiting?: Standing;
  /** Being taken back: the button waits for the Mac's answer. */
  taking?: boolean;
}

/** One message with pictures, each by the name the runner kept it under, and its words. */
export interface Sent extends Stamped {
  kind: 'shown';
  id?: string;
  pictures: string[];
  text?: string;
}

/** A question put to the person: a permission, or an AskUserQuestion. */
export interface Ask {
  /** The control request's id, which the answer carries back. */
  ask: string;
  /** Undefined until decided; then the verdict. */
  allowed?: boolean;
  /** Present when the tool was AskUserQuestion and every question could be read. */
  questions?: readonly Question[];
  /** What the call does, as the runner read its arguments. */
  does?: Call;
  reply?: Reply;
  /** Decided here, not yet taken up by the runner. */
  settling?: boolean;
  /** What an `Edit` replaces, so it can be read before it is allowed. */
  change?: Change;
}

/** A tool call. Carries the ask about it, when the CLI asked before running it. */
export interface ToolCall extends Stamped, Partial<Ask> {
  kind: 'tool';
  /** The `tool_use` id, which the result and the ask both name. */
  call?: string;
  tool: string;
  text: string;
  /** Undefined while running; then whether it succeeded. */
  ok?: boolean;
  detail?: string;
  /** The first line of `detail`. */
  head?: string;
  /** The full length, when `detail` was cut. */
  cut?: number;
  /** Was running when the runner restarted, so no result will come. */
  unrecorded?: boolean;
  /** Where the picture it returned lives, when it read one on this machine. */
  picture?: string;
  /** What it will change in the files it writes, as the reader predicts it. */
  hunks?: readonly Change[];
  /** Its files did not end up as predicted: the evaluator was wrong about it. */
  diverged?: boolean;
  /** The run a `Workflow` call launched. */
  launched?: Launched;
}

/** One edit to a file: which file, the text replaced, what replaced it, and whether everywhere. */
export interface Change {
  readonly path: string;
  readonly before: string;
  readonly after: string;
  readonly everywhere: boolean;
  /** Predicted only if these unknown programs left the file alone. */
  readonly assumed?: Assumed;
  /** One of several texts the file may end as. */
  readonly alternative?: Alternative;
}

/** An ask the fold could not attach to a call, drawn as its own entry. */
export interface Asking extends Stamped, Ask {
  kind: 'ask';
  tool: string;
  text: string;
}

/** A turn's cost, a note from the runner, or a day divider. */
export interface Noted extends Stamped {
  kind: 'turn' | 'note' | 'day';
  text: string;
}

/** An entry that is still, or was, a question — what the ask card draws. */
export type Questioned = (ToolCall & Ask) | Asking;

/**
 * Anything that names an ask. Not the id: a `ToolCall` carries two string ids,
 * `call` and `ask`, and a function taking `ask: string` accepts the wrong one and
 * files an answer under an id no runner quotes back.
 */
export type Identified = Pick<Ask, 'ask'>;

export function asking(entry: Entry): entry is Questioned {
  return (entry.kind === 'tool' || entry.kind === 'ask') && entry.ask !== undefined;
}

/**
 * A question still open, the only thing that can be answered. Its own type, so
 * the compiler holds "not yet decided" rather than a guard in every sender, where
 * one forgotten path answers twice.
 */
export type Unanswered = Questioned & { allowed?: undefined };

/** A question nobody has answered yet. */
export function pending(entry: Entry): entry is Unanswered {
  return asking(entry) && entry.allowed === undefined;
}
