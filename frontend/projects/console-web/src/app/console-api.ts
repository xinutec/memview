import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { Observable } from 'rxjs';

import {
  type Accepted,
  Commands,
  CALLS,
  type Conversation,
  type CorpusRead,
  type Decision,
  type Described,
  type Done,
  KINDS,
  type Landmark,
  type LoginCode,
  type LoginResult,
  type LoginStarted,
  type Message,
  type ModeChange,
  type Overview,
  type Page,
  type Printed,
  type Renaming,
  type Run,
  type Shown,
  type Start,
  type Stretched,
  type Summary,
  type SudoAnswer,
  type Task,
  type Timed,
  type Row,
  type Told,
  type Returned,
  type Unreached,
  type Withdrawal,
} from './models';
import { type Streamed, following } from './following-stream';
import { Link } from '@xinutec/ui-scaffold';
import { type Known } from './modes';
import { type Picture, fetchedAt, thumbnailAt } from './picture';
import { type Answers, type Notes } from './questions';

export type { Streamed } from './following-stream';

/** One draft as it is pushed: its whole document, base64. */
export interface DraftPush {
  readonly ulid: string;
  readonly update: string;
  readonly at: number;
}

@Injectable({ providedIn: 'root' })
export class ConsoleApi {
  private readonly http = inject(HttpClient);
  private readonly link = inject(Link);

  /** What this client saw of stretches the runner did not answer — see [[Reach]]. */
  reach(stretches: readonly Unreached[]): Observable<void> {
    return this.http.post<void>('/api/reach', stretches);
  }

  state(): Observable<Overview> {
    return this.http.get<Overview>('/api/state');
  }

  reading(): Observable<CorpusRead> {
    return this.http.get<CorpusRead>('/api/reading');
  }

  /** The page of events ending at `before`, a cursor from a previous page. */
  earlier(id: string, before: number): Observable<Page> {
    return this.http.get<Page>(`${session(id)}/earlier`, { params: { before } });
  }

  /** What the session can be told; `null` until it has answered. See [[suggest]]. */
  commands(id: string): Observable<Commands | null> {
    return this.http.get<Commands | null>(`${session(id)}/commands`);
  }

  landmarks(id: string): Observable<Landmark[]> {
    return this.http.get<Landmark[]>(`${session(id)}/landmarks`);
  }

  past(): Observable<Conversation[]> {
    return this.http.get<Conversation[]>('/api/past');
  }

  tasks(id: string): Observable<Task[]> {
    return this.http.get<Task[]>(`${session(id)}/tasks`);
  }

  task(id: string, task: string): Observable<Described> {
    return this.http.get<Described>(`${session(id)}/tasks/${encodeURIComponent(task)}`);
  }

  /**
   * What was done for each message from the one the cursor `from` is in the middle
   * of, to the last that begins before `to` where one is given.
   */
  did(id: string, from: number, to?: number): Observable<Done[]> {
    const params: Record<string, number> = to === undefined ? { from } : { from, to };
    return this.http.get<Done[]>(`${session(id)}/did`, { params });
  }

  /** The same for the message that begins at `at`. */
  didOne(id: string, at: number): Observable<Done> {
    return this.http.get<Done>(`${session(id)}/did/${at}`);
  }

  /** And one row of it whole: a file's change, and the calls behind it. */
  didRow(id: string, at: number, { part, key }: Row): Observable<Told> {
    const row = `${session(id)}/did/${at}/${encodeURIComponent(part)}`;
    return this.http.get<Told>(row, { params: { key } });
  }

  /** A workflow run the session launched: its agents by phase. */
  workflow(id: string, run: string): Observable<Run> {
    return this.http.get<Run>(`${session(id)}/workflows/${encodeURIComponent(run)}`);
  }

  /**
   * A stretch of one workflow agent's transcript: the newest page, the page
   * before `before`, or what came after `after`.
   */
  agent(
    id: string,
    run: string,
    agent: string,
    at: { before: number } | { after: number } | Record<string, never> = {},
  ): Observable<Stretched> {
    return this.http.get<Stretched>(agentOf(id, { run, agent }), { params: at });
  }

  /** What one `Bash` call did and printed, command by command: the session's, or an agent's. */
  printed(id: string, call: string, by?: Agent): Observable<Printed> {
    const of = by ? agentOf(id, by) : session(id);
    return this.http.get<Printed>(`${of}/printed/${encodeURIComponent(call)}`);
  }

  start(dir: string, prompt: string, resume?: string): Observable<Summary> {
    return this.http.post<Summary>('/api/sessions', { dir, prompt, resume } satisfies Start);
  }

  /** `message` is the phone's id for it, so a retry is answered without a second message. */
  send(id: string, text: string, message?: string): Observable<Accepted> {
    return this.http.post<Accepted>(`${session(id)}/input`, {
      text,
      id: message,
    } satisfies Message);
  }

  show(
    id: string,
    pictures: readonly Picture[],
    text: string,
    message?: string,
  ): Observable<Accepted> {
    const body: Shown = {
      pictures: pictures.map(({ data, mediaType }) => ({ data, media_type: mediaType })),
      text,
      id: message,
    };
    return this.http.post<Accepted>(`${session(id)}/image`, body);
  }

  /** Take a message back while its session has not read it — see [[Outbox]]. */
  withdraw(id: string, message: string): Observable<Returned> {
    return this.http.post<Returned>(`${session(id)}/withdraw`, {
      id: message,
    } satisfies Withdrawal);
  }

  pictureAt(id: string, name: string): string {
    return `${session(id)}/images/${encodeURIComponent(name)}`;
  }

  /** An image from anywhere on the web, fetched by the runner rather than the phone. */
  elsewhere(url: string, small = false): Observable<Blob> {
    return this.http.get(small ? thumbnailAt(url) : fetchedAt(url), { responseType: 'blob' });
  }

  decide(
    at: string,
    id: string,
    allow: boolean,
    why?: string,
    answers?: Answers,
    response?: string,
    notes?: Notes,
  ): Observable<Summary> {
    const body: Decision = {
      id,
      allow,
      why,
      answers,
      response,
      annotations:
        notes && Object.fromEntries(Object.entries(notes).map(([q, n]) => [q, { notes: n }])),
    };
    return this.http.post<Summary>(`${session(at)}/decide`, body);
  }

  /** A root password for a command waiting on one, or null to refuse it. */
  sudo(at: string, id: string, password: string | null): Observable<void> {
    return this.http.post<void>(`${session(at)}/sudo`, { id, password } satisfies SudoAnswer);
  }

  /** Start signing the account in again: the link to open. */
  login(): Observable<LoginStarted> {
    return this.http.post<LoginStarted>('/api/login', {});
  }

  /** The code the sign-in page showed, and how the exchange went. */
  loginCode(code: string): Observable<LoginResult> {
    return this.http.post<LoginResult>('/api/login/code', { code } satisfies LoginCode);
  }

  setMode(id: string, mode: Known): Observable<Summary> {
    return this.http.post<Summary>(`${session(id)}/mode`, { mode } satisfies ModeChange);
  }

  rename(id: string, title: string): Observable<Summary> {
    return this.http.post<Summary>(`${session(id)}/rename`, { title } satisfies Renaming);
  }

  stop(id: string): Observable<Summary> {
    return this.http.post<Summary>(`${session(id)}/stop`, {});
  }

  revive(id: string): Observable<Summary> {
    return this.http.post<Summary>(`${session(id)}/revive`, {});
  }

  /**
   * Hand over these drafts' documents; the runner answers with its own of each.
   * Untyped: [[Drafts]] checks what comes back field by field.
   */
  pushDrafts(entries: readonly DraftPush[]): Observable<unknown> {
    return this.http.post<unknown>('/api/sync/drafts', entries);
  }

  /** The drafts changed past `since`, and the cursor to ask from next. */
  pullDrafts(since: number): Observable<unknown> {
    return this.http.get<unknown>(`/api/sync/drafts?since=${since}`);
  }

  /** The session's events from `after`, then live, as server-sent events. */
  follow(id: string, after: number): Observable<Streamed> {
    return following(`${session(id)}/events`, after, parse, this.link);
  }
}

function session(id: string): string {
  return `/api/sessions/${encodeURIComponent(id)}`;
}

/** One agent of a workflow run. */
export interface Agent {
  readonly run: string;
  readonly agent: string;
}

function agentOf(id: string, { run, agent }: Agent): string {
  return `${session(id)}/workflows/${encodeURIComponent(run)}/agents/${encodeURIComponent(agent)}`;
}

/** Whether a `does` names a kind of call this client draws. */
function isCall(does: unknown): boolean {
  if (typeof does !== 'object' || does === null || !('kind' in does)) return false;
  return CALLS.some((known) => known === does.kind);
}

/**
 * Narrow a message from the wire, or drop it.
 *
 * The one place the shape is checked: `kind` against the list of what the
 * runner sends, so a variant added there without a generated type here is
 * refused at the boundary rather than drawn wrongly.
 */
function parse(data: unknown): Timed | undefined {
  if (typeof data !== 'string') return undefined;
  let value: unknown;
  try {
    value = JSON.parse(data);
  } catch {
    return undefined;
  }
  if (typeof value !== 'object' || value === null || !('kind' in value)) return undefined;
  const kind = KINDS.find((known) => known === value.kind);
  if (!kind) return undefined;
  if ('does' in value && !isCall(value.does)) return undefined;
  // eslint-disable-next-line @typescript-eslint/no-unsafe-type-assertion -- the kind is checked above; the fields are the runner's word
  return { ...value, kind } as Timed;
}
