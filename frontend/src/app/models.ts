/** API shapes — mirror the Rust serde structs. */

export interface Me {
  user_id: string;
  display_name: string;
  auth_enabled: boolean;
}

/** One memory, as a list shows it. */
export interface Card {
  name: string;
  /** Its name in words. */
  title: string;
  /** Inline HTML: in plain words where a session wrote them. */
  description: string;
  subject: string;
  /** user | feedback | project | reference. */
  mtype: string;
  /** One read is one session opening it on one day, its sweeps left out. */
  reads: number;
  created: string | null;
}

/** How often one session read something. */
export interface ReadBy {
  session: string;
  reads: number;
}

/** A subject another is linked with, and by how many links. */
export interface Near {
  subject: string;
  links: number;
}

/** Everything known about one subject. */
export interface SubjectPage {
  name: string;
  /** `project`, `work`, `tools` or `you`. */
  kind: string;
  /** One line on what it holds. */
  about: string;
  /** Most read first. */
  memories: Card[];
  /** Most links first. */
  near: Near[];
  readers: ReadBy[];
}

/** One session: what it reads. */
export interface SessionPage {
  name: string;
  /** The projects it changes files in, most days first, lately counting most. */
  works_in: string[];
  /** When it last did anything, ISO-8601. */
  last: string;
  /** What it has read, each with the session's own reads, most first. */
  memories: Card[];
}

/** One memory: what it says, who reads it and what it is connected to. */
export interface MemoryPage extends Card {
  modified: string | null;
  /** The session that wrote it, when it is still known by a name. */
  written_by: string | null;
  readers: ReadBy[];
  /** What it links and what links it, most read first. */
  near: Card[];
  /** Its description as its author wrote it, when `description` is in plain words. */
  written: string | null;
  html: string;
}

export interface IndexPage {
  html: string;
  count: number;
}

/** One memory a search found. */
export interface Hit extends Card {
  /** Where its text has what was searched for, as inline HTML. */
  passage: string | null;
}

/** What a search found. */
export interface Found {
  /** The best of them, best first. */
  hits: Hit[];
  /** How many there are. */
  found: number;
  /** Nothing has every word, so these have some of them: another question than the
   *  one asked, which the page says. */
  relaxed: boolean;
}

/** A subject as the map shows it. */
export interface SubjectDot {
  name: string;
  /** `project`, `work`, `tools` or `you`. */
  kind: string;
  /** One line on what it holds. */
  about: string;
  memories: number;
}

/** Two subjects whose memories link each other. */
export interface Tie {
  a: string;
  b: string;
  links: number;
  /** Whether it is the closest either of the two has: what the map draws. */
  closest: boolean;
}

/** Everything, on one page. */
export interface FrontPage {
  memories: number;
  /** Biggest first. */
  subjects: SubjectDot[];
  ties: Tie[];
  /** Who reads most, first. */
  readers: ReadBy[];
  /** The newest memories, newest first. */
  latest: Card[];
  /** When the reads were counted, ISO-8601; empty when they never were. */
  counted: string;
}

/** One thing that happened in the client — mirrors routes/telemetry.rs. */
export interface TelemetryEvent {
  /** `nav` for a route change, `tap` for a control. */
  kind: string;
  path: string;
  /** The control's visible text, verbatim; absent for a navigation. */
  label: string | null;
  /** The client's clock, epoch milliseconds — a batch arrives all at once, so
   *  the server's receive time cannot order the events inside it. */
  at: number;
}

/**
 * Who has been changing the files a query names — mirrors agents.rs.
 *
 * The companion to a memory search: that one asks what was written down, this
 * asks what was worked on, and a subtree nobody documented still has somebody
 * who knows it.
 */
export interface WorkMatch {
  name: string;
  /** Writes and edits across the matching files — what the ranking is on. */
  edits: number;
  /** Reads across the same files. Beside `edits`, never added to it. */
  reads: number;
  /** How many files match. */
  matching: number;
  /** The heaviest few of them, heaviest first: the evidence for the row. */
  files: WorkFile[];
}

/** One file a query matched, and how one agent used it. */
export interface WorkFile {
  path: string;
  /** The names this file used to have, newest last; absent for the ordinary case. */
  was?: string[];
  /** Every use, tool call and shell command together. */
  reads: number;
  edits: number;
  /** The machine this file is on, absent when it is this one. */
  host?: string;
}

/**
 * What a turn's work turned out to be. Mirrors `reader::doing::Verdict`.
 *
 * `unknown` is a real state, not a synonym for `ok`. An interruption is
 * not a result at all but a separate message, so the call it stopped never gets
 * an answer — collapsing it into either would invent one. The Rust doc says
 * exactly this; the word on the wire is `unknown`, and mirroring it here as
 * `'unrecorded'` from the prose is what dev-lint caught.
 */
export type Verdict = 'unknown' | 'ok' | 'failed' | 'rejected';

/**
 * What the text required for a command to run. Mirrors `shell::Reached`, whose
 * serde names are the wire's — `'a'` always, `'s'` only if what preceded it
 * succeeded, `'?'` under a condition the text cannot state.
 *
 * Three values, and every one of them is truthy. Written as `boolean` it
 * type-checked, mirrored nothing the server sends, and silenced the timeline's
 * uncertainty marker for the field's whole life (memview#1459).
 */
export type Reached = 'a' | 's' | '?';

/** One minute of one session's work. Mirrors `api::Moment`. */
export interface Moment {
  /** Unix minute, the key this row is opened by — with `agent`. */
  at: number;
  agent: string;
  /** Absent for work that belongs to no project directory. */
  project?: string;
  /** Set when the work happened on another machine, over `ssh`/`kubectl`. */
  host?: string;
  kind: string;
  /** How many activities this minute folded into one row. */
  n: number;
  /**
   * Index into `Timeline.episodes` — which instruction this was part of.
   *
   * Absent for work with no prompt above it in its transcript, which is what a
   * resumed session looks like from the outside.
   */
  episode?: number;
  verdict: Verdict;
  /**
   * How many effects opening this row would show.
   *
   * 12.6% of rows are 0, measured over the live artefact — 58,644 of
   * 466,951, and 27 of the newest 200. A `test` or `build` minute need not
   * touch a file. Drawn on the row so a tap is never spent learning there was
   * nothing to learn, and so a 936-effect turn announces itself first.
   */
  effects: number;
}

/** A page of the timeline, and the shape of everything the filter matched. */
/** One instruction, and the stretch of work carried out under it. */
export interface TimelineEpisode {
  agent: string;
  /**
   * The minute of its FIRST row, which may be older than anything on this page:
   * an episode says how large the stretch was, not how much of it fitted.
   */
  at: number;
  until: number;
  n: number;
}

export interface Timeline {
  moments: Moment[];
  /**
   * The instructions the moments were carried out under, referenced by
   * `Moment.episode`. Only those this page touches.
   */
  episodes: TimelineEpisode[];
  /**
   * Kinds of work across the WHOLE filtered range, biggest first — `[kind, n]`.
   * Two hundred rows cannot show the shape of two hundred thousand, so the
   * server counts it and the page draws it beside them.
   */
  summary: [string, number][];
  total: number;
  failed: number;
}

/**
 * What one effect did. Mirrors `reader::effects::Did`.
 *
 * One letter, because that is what the wire carries. The artefact holds
 * hundreds of thousands of these and is read over a VPN, so every variant is
 * `#[serde(rename)]`d to a character. Spelling them out here as `'read' |
 * 'wrote' | …` type-checked, rendered, and passed its own test — because the
 * fixture had been written from the same wrong assumption. `dev-lint`'s
 * wire-mirror check is what caught it.
 */
export type Did =
  /** Opened and read. */
  | 'r'
  /** Changed: a `>` redirect, a `sed -i`, the destination of a `cp`, an `rm`. */
  | 'w'
  /**
   * Searched *in*. Kept apart from a plain read because "who grepped for this"
   * and "who read this" are different questions.
   */
  | 's'
  /** Named a subject the text does not determine — see `Evidence.unnamed`. */
  | 'u'
  /**
   * The same, for one whose DIRECTORY the text gave. `path` holds that
   * directory.
   *
   * Not a pattern, and never to be drawn as the file. A locus is what the
   * subject is rooted at, not a set it belongs to, so rendering `path` bare
   * would claim a name the reader declined to give (memview#1458).
   */
  | 'l';

/** One thing a turn did, and the command that did it. Mirrors `api::Effect`. */
export interface Effect {
  at: number;
  agent: string;
  did: Did;
  /** Absent when the subject could not be named — see `Evidence.unnamed`. */
  path?: string;
  /** A glob or search pattern, where the subject was a set and not a file. */
  pattern?: string;
  host?: string;
  /** Verbatim. */
  command: string;
  /**
   * What the TEXT required for this command to run — mirrors `shell::Reached`.
   *
   * Not a boolean, and typing it as one hid a defect for the whole life of
   * the field (memview#1459). The wire sends `'a'`, `'s'` or `'?'`; all three
   * are truthy, so a template testing `!e.reached` never fired and every effect
   * drew as certain. Use [certain] — this alone cannot answer it.
   */
  reached: Reached;
  verdict: Verdict;
  /**
   * Whether this use may be attributed: the server's join of [reached] and
   * [verdict], via `Verdict::admits`.
   *
   * One-sided — `false` means "cannot say", never "did not run". Joining
   * the two fields here would be a third copy of a rule that lives in one place.
   */
  certain: boolean;
}

/** What a turn did, keyed by the `(agent, at)` a timeline row already carries. */
export interface Evidence {
  effects: Effect[];
  total: number;
  /**
   * Effects whose subject nobody could name.
   *
   * Drawn, never dropped. 7,305 of these exist in the artefact, and a
   * panel showing only what resolved would read as a complete account of the
   * turn. Saying "and 12 more this could not name" is the difference between
   * evidence and a summary.
   */
  unnamed: number;
}

/** One row of a ranked table in the corpus survey. */
export interface Ranked {
  name: string;
  n: number;
}

/** A path, command or host with both directions. */
export interface Both {
  name: string;
  reads: number;
  writes: number;
}

/**
 * What the reader makes of every shell command the fleet has run.
 *
 * Mined nightly, not computed on request. The survey takes 13 seconds over
 * 146k commands, so `corpus_at` is the age of the answer and the page says so —
 * a figure here and a figure from `--bin shell-files` can differ by a night and
 * by nothing else.
 *
 * Every list is truncated; no total is. The counts above each list are
 * over everything, and the lists are the top of it. A summary whose total was
 * the length of its own list is the failure this shape is built to avoid.
 */
export interface CorpusRead {
  /** When the corpus was last written, epoch seconds. */
  corpus_at: number | null;
  calls: number;
  unparsed: number;
  /** Commands *run* — a determinate loop is unrolled before this counts it. */
  commands: number;
  unrolled: number;
  handled: number;
  unhandled: number;
  /**
   * Calls to a function the calling script declares.
   *
   * In `commands` and not in `handled`. Splitting these out of `unhandled`
   * must not raise `understood` — nothing more was read, and a rate that rose
   * because calls left the denominator is a different fact from one that rose
   * because the reader learned something.
   */
  local: number;
  /**
   * Calls whose command NAME is a variable nobody bound — `$BIN`, `${TOOL}`.
   *
   * The same standing as `local`, and for the same reason. `$BIN` names a
   * different program in every script that sets it, so no table entry could
   * ever match it; and nothing was read either, so it is in `commands` and not
   * in `handled`.
   */
  from_a_variable: number;
  /** `handled` over `commands`, computed server-side so two clients cannot
   *  round it two ways. */
  understood: number;
  reads: number;
  writes: number;
  distinct_paths: number;
  /** File uses by what had to hold for the command naming them to run. */
  always: number;
  on_success: number;
  sometimes: number;
  /** Those an outcome confirms actually happened. */
  certain: number;
  /**
   * Uses whose subject the text does not determine — `$f` bound by a loop the
   * transcript never shows.
   *
   * This is the honest ceiling, and it is drawn beside the coverage rather
   * than below it. It is a property of the corpus, not of the reader: a name
   * fed in at runtime has no answer in the text, and inventing one would be
   * worse than counting it unknown.
   */
  unnamed: number;
  opaque: number;
  unnamed_by_word: number;
  unnamed_bounded: number;
  /**
   * Subjects with a locus but no language — the directory is written out and
   * only the leaf is unknown, `Verified/Geo/${s%%:*}`.
   *
   * Weaker than `unnamed_bounded` and stronger than nothing. A glob gives
   * the language too; this gives only the directory the answer is rooted at. It
   * is still counted in `unnamed`, because a locus is not a name.
   */
  unnamed_located: number;
  unnamed_computed: number;
  /**
   * Python operations whose path is one of a known finite set of literals.
   *
   * These moved OUT of `unnamed_computed`, which fell from 5,953 to 3,231
   * when the reader learned to keep a name's several literal bindings. Showing
   * one without the other would read as 2,719 subjects becoming known, and
   * nothing became known: one of the set ran, and which is still not knowable.
   */
  unnamed_python_set: number;
  /** The JavaScript reader's share of the same total, never shown before. */
  unnamed_javascript: number;
  refused_here: number;
  /**
   * Tables the fleet's SQL read and changed.
   *
   * Never added to `reads`/`writes`. A table is not a file, and measured
   * over this corpus SQL names a file exactly never — no `INTO OUTFILE`, no
   * `LOAD DATA INFILE`, no sqlite `.read`. Folding them together would inflate
   * the file figure with subjects that have no path.
   */
  table_reads: number;
  table_writes: number;
  distinct_tables: number;
  tables: Both[];
  sql: Ranked[];
  doing: Ranked[];
  renames: number;
  busiest: Both[];
  writers: Both[];
  hosts: Both[];
  unread: Ranked[];
  /** The local functions — the same shape as `unread`, and deliberately not the
   *  same list: one is a worklist, the other can never be worked. */
  local_names: Ranked[];
  /** The variable-named calls, beside `local_names` and for the same reason:
   *  neither list can ever be worked. */
  variable_names: Ranked[];
  opaque_words: Ranked[];
}
