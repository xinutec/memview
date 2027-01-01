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
