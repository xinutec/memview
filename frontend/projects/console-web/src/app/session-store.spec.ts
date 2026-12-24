import { TestBed } from '@angular/core/testing';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Observable, of, Subject } from 'rxjs';

import { ConsoleApi, type Streamed } from './console-api';
import { Local } from './local';
import { type Done, type EditRecord, Entry, Page, Timed, type Waiting } from './models';
import { SessionStore, unseen } from './session-store';
import { first, last, nth } from './testing';

/** When a dropped stream says it is next asked for. */
const AGAIN = 1_796_400_000_000;

/** One stream the store opened, and the handles to drive it from the test. */
interface Opened {
  readonly id: string;
  /** What the store said it already held. Zero means "nothing, send everything". */
  readonly after: number;
  readonly send: (event: Timed, seq: number) => void;
  readonly reset: () => void;
  /** The runner's per-connection marker: the replay is over. */
  readonly caughtUp: () => void;
  /** The tunnel dropping. The browser retries, so this is "not right now". */
  readonly offline: () => void;
  closed: boolean;
}

/**
 * A runner that never answers unless the test tells it to.
 *
 * The point of these tests is what the *store* says on the way in, so the stub
 * records the request and hands back the levers rather than simulating a server.
 */
class Runner {
  readonly opened: Opened[] = [];

  follow(id: string, after: number): Observable<Streamed> {
    return new Observable<Streamed>((to) => {
      const stream: Opened = {
        id,
        after,
        send: (event, seq) => to.next({ kind: 'event', event, seq }),
        reset: () => to.next({ kind: 'reset' }),
        caughtUp: () => to.next({ kind: 'caught-up' }),
        offline: () => to.next({ kind: 'offline', again: AGAIN }),
        closed: false,
      };
      this.opened.push(stream);
      return () => (stream.closed = true);
    });
  }

  /** What the Mac has kept of each call's predictions. Set by the test. */
  kept: EditRecord = { edited: [], diverged: [] };

  /** When set, the record arrives when the test says, not at once. */
  late?: Subject<EditRecord>;

  edits(): Observable<EditRecord> {
    return this.late ?? of(this.kept);
  }

  /** What was done, by the stretch asked about: `from` alone, or `from-to`. */
  readonly stretches: string[] = [];
  done: Done[] = [];

  did(_id: string, from: number, to?: number): Observable<Done[]> {
    this.stretches.push(to === undefined ? `${from}` : `${from}-${to}`);
    return of(this.done);
  }

  /** What a page fetched by cursor comes back with. Set by the test. */
  page: Page = { events: [], from: 0 };
  /** The cursors asked for, in order. */
  readonly asked: number[] = [];

  earlier(_id: string, before: number): Observable<Page> {
    this.asked.push(before);
    return of(this.page);
  }

  /** The stream opened most recently, which is the one under test. */
  get latest(): Opened {
    return last(this.opened);
  }
}

const said = (entries: readonly Entry[]): string[] =>
  entries.flatMap((entry) => (entry.kind === 'said' ? [entry.text] : []));

describe('SessionStore', () => {
  let runner: Runner;
  let store: SessionStore;

  beforeEach(() => {
    runner = new Runner();
    TestBed.configureTestingModule({
      providers: [{ provide: ConsoleApi, useValue: runner }],
    });
    // A database of this test's own, before anything reaches for it: [[Kept]]
    // keeps the offline copy in it, and two tests sharing one would read each
    // other's transcripts.
    TestBed.inject(Local).under(`t${Math.random().toString(36).slice(2)}`);
    store = TestBed.inject(SessionStore);
  });

  afterEach(async () => {
    TestBed.inject(Local).close();
    await Promise.resolve();
  });

  /** Say something, as the runner would, and number it. */
  function say(text: string, seq: number): void {
    runner.latest.send({ kind: 'text', text }, seq);
    runner.latest.send({ kind: 'turn', cost_usd: 0, turns: 1, duration_ms: 0 }, seq + 1);
  }

  it('takes the list from the stream, and keeps an accepted send until one as new', () => {
    const held = store.open('s1');
    const m: Waiting = { id: 'm', text: 'rename the branch', at: 0, stands: 'unread' };
    store.accepted('s1', 20, m);
    // From before the send, late on the stream: the answer to the send stands.
    runner.latest.send({ kind: 'messages', taken: 10, messages: [] }, 1);
    expect(unseen(held.listed(), held.accepted())).toEqual([m]);
    // As new and listing it as read: the stream's word.
    runner.latest.send({ kind: 'messages', taken: 30, messages: [{ ...m, stands: 'read' }] }, 2);
    expect(unseen(held.listed(), held.accepted())).toEqual([{ ...m, stands: 'read' }]);
    expect(held.accepted(), 'let go of once a list as new arrived').toEqual([]);
  });

  it('knows the edits the Mac kept as soon as a session is opened', () => {
    runner.kept = {
      edited: [{ call: 'b1', hunks: [{ path: '/a.rs', before: 'one\n', after: 'two\n' }] }],
      diverged: [{ call: 'b1', paths: ['/a.rs'] }],
    };
    const held = store.open('s1');
    expect(held.edited().get('b1')).toEqual([
      { path: '/a.rs', before: 'one\n', after: 'two\n', everywhere: false },
    ]);
    expect(held.diverged().has('b1')).toBe(true);
  });

  it('adds an edit the moment the runner announces it', () => {
    const held = store.open('s1');
    first(runner.opened).send(
      { kind: 'edited', call: 'b2', hunks: [{ path: '/b.rs', before: '', after: 'new\n' }] },
      1,
    );
    expect(held.edited().get('b2')?.[0]?.after).toBe('new\n');
  });

  it('keeps an edit the stream announced when the record arrives after it', () => {
    // The record is fetched beside the stream, and either can land first. It
    // used to REPLACE what was held, so a slow record wiped an edit the stream
    // had just drawn — seen in the browser suite under load, a marker that never
    // appeared.
    runner.late = new Subject<EditRecord>();
    const held = store.open('s1');
    first(runner.opened).send(
      { kind: 'edited', call: 'b2', hunks: [{ path: '/b.rs', before: '', after: 'new\n' }] },
      1,
    );
    runner.late.next({
      edited: [{ call: 'b1', hunks: [{ path: '/a.rs', before: 'one\n', after: 'two\n' }] }],
      diverged: [{ call: 'b1', paths: ['/a.rs'] }],
    });
    expect([...held.edited().keys()].sort()).toEqual(['b1', 'b2']);
    expect(held.diverged().has('b1')).toBe(true);
  });

  it('resumes a session it is re-entered rather than reading it again', () => {
    // The whole reason this store exists. Held in the view, the transcript died
    // with it, so going back to the list and in again threw away every page
    // somebody had scrolled back to load — silently, and looking like a reload.
    const held = store.open('one');
    expect(runner.latest.after).toBe(0);
    say('an answer', 10);
    expect(said(held.entries())).toContain('an answer');

    store.leave('one');
    expect(first(runner.opened).closed).toBe(true);

    const again = store.open('one');
    expect(again).toBe(held);
    expect(said(again.entries())).toContain('an answer');
    expect(runner.latest.after).toBe(11);
  });

  it('asks for everything when it has nothing, and only then', () => {
    store.open('fresh');
    expect(runner.latest.after).toBe(0);
    // Numbered events move it forward; the unnumbered ones the runner sends when
    // it has dropped events must not move it back, or the next reconnect would
    // ask for the conversation from the top.
    say('first', 4);
    runner.latest.send({ kind: 'trouble', detail: 'dropped' }, 0);
    store.leave('fresh');
    store.open('fresh');
    expect(runner.latest.after).toBe(5);
  });

  it('empties what it holds when the runner says the stream starts again', () => {
    // The one case where keeping the transcript is wrong: a replay would be
    // appended to a copy of itself, and the two are indistinguishable.
    const held = store.open('restarted');
    say('before', 8);
    expect(held.entries().length).toBeGreaterThan(0);

    runner.latest.reset();
    expect(held.entries()).toEqual([]);

    store.leave('restarted');
    store.open('restarted');
    expect(runner.latest.after).toBe(0);
  });

  it('opening a session twice leaves one stream running', () => {
    store.open('twice');
    store.open('twice');
    expect(runner.opened.length).toBe(2);
    expect(first(runner.opened).closed).toBe(true);
    expect(nth(runner.opened, 1).closed).toBe(false);
  });

  it('lets go of what it was doing when the stream starts again', () => {
    // A turn that ends during a reconnect ends for nobody. `doing` is
    // cleared by the `turn` event, so a console that replaced itself mid-turn
    // left the page showing a session working, timer running, for as long as it
    // stayed open — while the front page, reading the runner's own flag, said
    // idle. A re-seed means this client knows nothing about the present, and
    // `spoken` is how it says so rather than claiming the session is idle.
    const held = store.open('restarted');
    // The boundary first, as every connection sends it — see [Held.live].
    runner.latest.caughtUp();
    runner.latest.send({ kind: 'busy', status: 'requesting' }, 1);
    expect(held.doing()).toBe('requesting');
    expect(held.spoken()).toBe(true);

    runner.latest.reset();

    expect(held.doing()).toBeUndefined();
    expect(held.since()).toBeUndefined();
    expect(held.spoken()).toBe(false);
  });

  it('does not let the replayed transcript answer for the present', () => {
    // The defect this exists for, reported from the phone:
    // the page said `idle` for twelve minutes over a session that was working
    // the whole time, so messages sent to it looked like messages going nowhere.
    //
    // The seed is the tail of the transcript and it ends, as almost every tail
    // does, with the `turn` that closed the *previous* piece of work. Applied as
    // if it were news, that clears `doing` and — the real damage — sets `spoken`,
    // which switches off the fallback to the runner's own flag. The CLI
    // announces a status only when it CHANGES, so a session already working when
    // this client joined says nothing further until it stops: nothing ever
    // corrects the claim.
    //
    // The runner marks the boundary per connection, once the backlog is
    // flushed. Everything before it is history and may not speak for now.
    const held = store.open('seeded');
    runner.latest.send({ kind: 'busy', status: 'requesting' }, 1);
    runner.latest.send({ kind: 'turn', cost_usd: 0, turns: 3, duration_ms: 1000 }, 2);
    runner.latest.caughtUp();

    expect(held.doing(), 'history says nothing about what is happening now').toBeUndefined();
    expect(
      held.spoken(),
      'the replay is not the stream speaking, so the summary still answers',
    ).toBe(false);

    // And the first genuinely live status takes over, as it always did.
    runner.latest.send({ kind: 'busy', status: 'tool_use' }, 4);
    expect(held.doing()).toBe('tool_use');
    expect(held.spoken()).toBe(true);
  });

  it('closes the stream when the reader jumps, so nothing is appended under the past', () => {
    // The reason a jump is not just another page. Left running, the next
    // thing the session said would land under an hour-old page with nothing
    // between them and no way to tell the join from a continuation.
    const held = store.open('jumper');
    say('the newest thing', 20);

    store.goTo('jumper', 4096).subscribe();

    expect(runner.asked).toEqual([4096]);
    expect(first(runner.opened).closed, 'the live stream is left behind').toBe(true);
    expect(held.adrift()).toBe(true);
    // And nothing is claimed about the present any more: the stream that would
    // have said is closed, so a spinner left running would be from before.
    expect(held.live()).toBe(false);
    expect(held.spoken()).toBe(false);
    expect(held.doing()).toBeUndefined();
  });

  it('replaces what is on screen with the page jumped to, rather than gluing them', () => {
    // Prepending is right for the page BEFORE this one and wrong for somewhere
    // else entirely — it would invent a conversation that never happened.
    const held = store.open('jumper');
    say('the newest thing', 20);
    runner.page = {
      events: [{ kind: 'text', text: 'what was said back then' }],
      from: 3000,
    };

    store.goTo('jumper', 4096).subscribe();

    const texts = said(held.entries());
    expect(texts).toContain('what was said back then');
    expect(texts, 'the live page is gone, not above it').not.toContain('the newest thing');
    // The cursor moves to where that page began, so reading further back from a
    // jump continues from there rather than from the live end.
    expect(held.cursor()).toBe(3000);
  });

  it('throws the jumped-to page away on the way back to now', () => {
    // The stream about to arrive replays the end of the file. Keeping the middle
    // of it as well would draw the same conversation twice with a hole between.
    const held = store.open('jumper');
    say('the newest thing', 20);
    runner.page = { events: [{ kind: 'text', text: 'back then' }], from: 3000 };
    store.goTo('jumper', 4096).subscribe();

    const again = store.rejoin('jumper');

    expect(again).toBe(held);
    expect(held.adrift()).toBe(false);
    expect(held.entries()).toEqual([]);
    expect(held.cursor()).toBe(0);
    // Everything, because nothing is held to resume from.
    expect(runner.latest.after).toBe(0);
    expect(runner.latest.closed).toBe(false);
  });

  it('forgets the transcripts nobody has looked at for longest', () => {
    // A phone is not the place to hold every conversation ever opened. The one
    // being read is never a candidate — it has a stream on it.
    for (const id of ['a', 'b', 'c', 'd', 'e']) {
      store.open(id);
      say(`in ${id}`, 2);
      store.leave(id);
    }
    store.open('a');
    expect(runner.latest.after).toBe(0);
    store.leave('a');
    store.open('e');
    expect(runner.latest.after).toBe(3);
  });

  describe('a stream that drops', () => {
    // The browser retries on its own, about every three seconds, so a marker on
    // the raw state
    // would blink at a reader whose connection is fine. What is drawn is
    // CONTINUOUS loss.
    //
    // Fake timers are installed and removed AROUND each test rather than inside
    // it: a failed assertion skips whatever follows it, and one leaked set of fake
    // timers stalled the next three tests into their own timeouts.
    beforeEach(() => vi.useFakeTimers());
    afterEach(() => vi.useRealTimers());

    it('says nothing in the gap before the first attempts are made', () => {
      // The blink this exists to prevent: three seconds of disconnection is the
      // ORDINARY case, not news.
      const held = store.open('s1');
      runner.latest.offline();
      expect(held.link.worth(), 'warned the instant the stream dropped').toBeUndefined();
      vi.advanceTimersByTime(3000);
      expect(
        held.link.worth(),
        'warned while the first attempts were still to come',
      ).toBeUndefined();
    });

    it('says so once the stream has been down long enough', () => {
      const held = store.open('s1');
      runner.latest.offline();
      vi.advanceTimersByTime(8000);
      expect(held.link.worth()).toEqual({ kind: 'stream', again: AGAIN });
    });

    it('takes it back the moment anything arrives', () => {
      const held = store.open('s1');
      runner.latest.offline();
      vi.advanceTimersByTime(8000);
      expect(held.link.worth()).toEqual({ kind: 'stream', again: AGAIN });
      runner.latest.send({ at: 2, kind: 'text', text: 'back' }, 1);
      expect(held.link.worth(), 'the marker outlived the reconnection').toBeUndefined();
    });

    it('starts the count again rather than carrying it, on a second drop', () => {
      const held = store.open('s1');
      runner.latest.offline();
      vi.advanceTimersByTime(5000);
      runner.latest.send({ at: 1, kind: 'text', text: 'briefly back' }, 1);
      runner.latest.offline();
      vi.advanceTimersByTime(5000);
      expect(held.link.worth(), 'the first drop’s count was still running').toBeUndefined();
      vi.advanceTimersByTime(3000);
      expect(held.link.worth()).toEqual({ kind: 'stream', again: AGAIN });
    });

    it('does not count down for a transcript nobody is reading', () => {
      // Leaving closes the stream, so the drop that follows is this app's own
      // doing and is not news.
      const held = store.open('s1');
      runner.latest.offline();
      store.leave('s1');
      vi.advanceTimersByTime(60_000);
      expect(held.link.worth()).toBeUndefined();
    });
  });

  describe('a session read before', () => {
    /** What this phone kept of `s` last time, as [[Kept]] writes it. */
    async function keptBefore(...texts: string[]): Promise<void> {
      const entries: Entry[] = texts.map((text) => ({ kind: 'said', text }));
      await TestBed.inject(Local).set('kept-s', { entries });
    }

    /** Long enough for storage to answer, and no longer. */
    const settle = () => new Promise((resolve) => setTimeout(resolve, 20));

    it('shows what this phone kept at once, before the Mac says anything', async () => {
      await keptBefore('from last time');
      const held = store.open('s');
      await settle();
      expect(said(held.entries())).toEqual(['from last time']);
      expect(held.source()).toBe('kept');
      expect(held.unanswered(), 'slow is not failed').toBe(false);
    });

    it('keeps the copy on screen through the reset and the replay, and swaps once at the end', async () => {
      await keptBefore('from last time');
      const held = store.open('s');
      await settle();
      runner.latest.reset();
      runner.latest.send({ kind: 'joined', earlier: 0, from: 0, restarted: false }, 1);
      say('the conversation itself', 2);
      expect(said(held.entries()), 'a half-arrived page replaced the copy').toEqual([
        'from last time',
      ]);

      runner.latest.caughtUp();
      expect(said(held.entries())).toEqual(['the conversation itself']);
      expect(held.source()).toBe('stream');
    });

    it('swaps the list in with the conversation it goes with, not before', async () => {
      // A list newer than the copy on screen drops a message the copy has not got
      // to yet: the two arrive together or the message is on neither.
      await keptBefore('from last time');
      const held = store.open('s');
      await settle();
      const before = { id: 'm', text: 'rename the branch', at: 0, stands: 'unread' as const };
      runner.latest.reset();
      runner.latest.send({ kind: 'messages', taken: 10, messages: [before] }, 1);
      runner.latest.send({ kind: 'prompt', text: 'rename the branch', id: 'm' }, 2);
      runner.latest.send({ kind: 'messages', taken: 20, messages: [] }, 3);
      expect(held.listed(), 'swapped ahead of its conversation').toBeUndefined();
      runner.latest.caughtUp();
      expect(held.listed()).toEqual({ taken: 20, messages: [] });
    });

    it('says it is a copy only once the Mac has failed to answer', async () => {
      await keptBefore('from last time');
      const held = store.open('s');
      await settle();
      runner.latest.offline();
      expect(held.unanswered()).toBe(true);
      // Answering again is answering, whatever is still on screen.
      runner.latest.send({ kind: 'joined', earlier: 0, from: 0, restarted: false }, 1);
      expect(held.unanswered()).toBe(false);
    });

    it('does not cover a conversation that has already started arriving', async () => {
      await keptBefore('from last time');
      const held = store.open('s');
      runner.latest.send({ kind: 'joined', earlier: 0, from: 0, restarted: false }, 1);
      say('the conversation itself', 2);
      runner.latest.caughtUp();
      await settle();
      expect(said(held.entries())).toEqual(['the conversation itself']);
    });
  });

  describe('what was done', () => {
    const done = (message: string, calls: number): Done => ({
      at: 0,
      message,
      said: message,
      latest: true,
      calls,
      failed: 0,
      running: 0,
      changed: [],
      checked: [],
      commits: [],
      outside: [],
    });
    const joined = (from: number): Timed => ({
      kind: 'joined',
      earlier: 0,
      from,
      restarted: false,
    });

    it('is asked for the stretch on screen, and a page read further back for its own', () => {
      const held = store.open('s');
      runner.done = [done('late', 2)];
      runner.latest.send(joined(900), 1);
      runner.latest.caughtUp();
      expect(runner.stretches).toEqual(['900']);
      runner.done = [done('early', 7)];
      // A page in the middle of the work for one message tells of no other.
      runner.page = { events: [{ kind: 'text', text: 'on it' }], from: 600 };
      store.earlier('s').subscribe();
      expect(runner.stretches).toEqual(['900']);
      runner.page = { events: [{ kind: 'prompt', text: 'Go', id: 'early' }], from: 300 };
      store.earlier('s').subscribe();
      expect(runner.stretches).toEqual(['900', '300-600']);
      expect([...held.done().keys()]).toEqual(['late', 'early']);
      // A jump is to a page of its own: nothing of what was held is on it.
      runner.done = [done('older', 3)];
      runner.page = { events: [], from: 50 };
      store.goTo('s', 80).subscribe();
      expect(runner.stretches.at(-1)).toBe('50-80');
      expect([...held.done().keys()]).toEqual(['older']);
    });

    it('is read again once calls have ended, and once for several', () => {
      vi.useFakeTimers();
      const held = store.open('s');
      runner.latest.send(joined(900), 1);
      // A replayed result is not a call ending now.
      runner.latest.send({ kind: 'tool_result', id: 'a', ok: true, detail: '' }, 2);
      runner.latest.caughtUp();
      vi.advanceTimersByTime(5000);
      expect(runner.stretches).toEqual(['900']);
      runner.done = [done('m', 2)];
      runner.latest.send({ kind: 'tool_result', id: 'b', ok: true, detail: '' }, 3);
      runner.latest.send({ kind: 'tool_result', id: 'c', ok: true, detail: '' }, 4);
      expect(runner.stretches).toEqual(['900']);
      vi.advanceTimersByTime(1000);
      expect(runner.stretches).toEqual(['900', '900']);
      expect(held.done().get('m')?.calls).toBe(2);
      // Not for a conversation left behind.
      runner.latest.send({ kind: 'tool_result', id: 'd', ok: true, detail: '' }, 5);
      store.leave('s');
      vi.advanceTimersByTime(5000);
      expect(runner.stretches).toEqual(['900', '900']);
    });
  });
});

describe('unseen', () => {
  const listedAs = (id: string, stands: Waiting['stands']): Waiting => ({
    id,
    text: id,
    at: 0,
    stands,
  });

  it('shows a send the Mac accepted until the stream lists as new', () => {
    // The answer to the send arrived before the stream's list: shown from it.
    const sent = { taken: 20, message: listedAs('m', 'unread') };
    expect(unseen(undefined, [sent]).map((it) => it.id)).toEqual(['m']);
    // A list from before the send, late on the stream, does not take it away.
    expect(unseen({ taken: 10, messages: [] }, [sent]).map((it) => it.id)).toEqual(['m']);
  });

  it('lets go of it for a list as new, which follows its echo when it lacks it', () => {
    const sent = { taken: 20, message: listedAs('m', 'unread') };
    expect(unseen({ taken: 30, messages: [] }, [sent])).toEqual([]);
  });

  it('shows the stream’s word on a message both have', () => {
    const sent = { taken: 20, message: listedAs('m', 'unread') };
    const listed = { taken: 10, messages: [listedAs('m', 'read')] };
    expect(unseen(listed, [sent])).toEqual([listedAs('m', 'read')]);
  });
});
