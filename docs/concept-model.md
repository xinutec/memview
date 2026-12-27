# Concept model

Design for the layers above the reader: **lifting** what the fleet executed into
the concepts it was executing, and **lowering** a concept back into a command
that does the same thing.

**Status: eleven lenses and five instruments are BUILT; every one after the
first was chosen by a census, not guessed.** `bash-corpus --said` + `said-report`
mine and read the description corpus; `reader/src/concept.rs` lifts and lowers
`Rewrite`, `Page`, `Search`, `List`, `Measure`, `History`, `Status`, `Stage`,
`Commit`, `Write` and `Poll` — and answers every miss by name (`concept::Why`)
— with gates 1–3 in `reader/tests/suite/concept.rs`; `concept-report` is the census,
balanced to the unit. Adding `Page` took the lift rate from 0.18% to **13.06%
of steps**, `Search` to **17.32%**, `List` to **18.04%**, `History` to **19.30%**, the git working-tree three to
**20.98%**, `Measure` to **21.86%** and repairing the `--` operand count to
**21.87%** (census 2026-09-11) — the diminishing return is the census working,
not failing.

⚠ **Do not quote these figures from here — run `concept-report`.** They are a
reading of the frozen `bash-corpus-2026-09-05-resolver-baseline.jsonl`, and the
nightly corpus has moved since. The SHAPE (a curve flattening as the census is
obeyed) is the durable claim; the numbers are its evidence on the day.

⚠ **The single-step queue is essentially exhausted, and a tenth lens is not the
next work.** 70.2% of what remains touches no file at all (`cd`, `echo`, `sleep`)
and another 10.9% is a carrier whose content lifts as its own steps. Gate 4's
finding below says why the next layer is the EPISODE, and **instrument 5, the
episode census, is BUILT (2026-10-05)**: its first reading, under *The fifth
instrument*, measures the claim gate 4 could only state.

⚠ **`Write` is the one lens the episode census chose (2026-10-10).** `cat > f
<<'EOF'` was read as `cat` showing its input, so inside an episode a file being
written looked like a file being read — the author's own top verb for it was
*add*, then *write*. It carries the text, since the text is the act and a concept
must lower; a body under an unquoted delimiter that could expand is `None`, the
text-level hole. `>>` refuses by name (`Why::Appends`): the file afterwards is not
the text. The lift rate on the 2026-10-05 corpus went from 21.18% to 21.48% —
small, as the paragraph above predicts — and the act's top verb became *write*.

⚠ **`Poll` is the first lens read off the TREE, not a step (2026-10-10).** The
reader unrolls a loop into steps, so by the time a step exists the loop is gone
(a `for` run out leaves a step for each value; a `while` leaves nothing), and
`concept::poll` reads the `while`/`until` node, and `concept-report` counts loops
beside the step balance rather than inside it, since every step in the loop
still lifts on its own. The probe is carried verbatim, as the printer prints it.
On the 2026-10-05 corpus 76% of the outer script's `while`/`until` loops are pure
waits — one `sleep` and nothing else. The census names the rest: `while read`
steps through its input (`Why::ReadsInput`, a loop that is not a wait whatever its
body holds), and a body doing more than pausing (`Why::LoopDoesMore`), which is
where the counted wait — `n=$((n+1))`, `[ $n -ge 240 ]` — sits, and so where
`bound` came from: a `for` over a counted range (`$(seq 1 N)`, `{1..N}`) that
breaks when its check passes and then sleeps is a `Poll` with `bound: Some(N)`,
in either spelling (`CHECK && break`, `if CHECK; then break; fi`). That took
`Poll` from 5,404 to 6,998 of 11,045 loops. Two more spellings that drop
nothing took it to 7,435: `CHECK || break` (leave when a one-pipeline check
fails, the wait a lowered `! CHECK && break` spells) and the pause as
`/bin/sleep` or `command sleep`. `concept-report` now prints what the bodies
that still refuse hold, as the set of their commands' first words, and that
table names what is left: a bound kept in the statement BEFORE the loop
(`n=0; until CHECK || [ $n -ge 240 ]`, `end=$((SECONDS+420)); until [ $SECONDS
-ge $end ]`), which the loop node alone cannot read; a probe bound to a name and
then tested (`s=$(gh run view …); [ "$s" = completed ] && break`); an `echo`
beside the `break` that announces the outcome; and `for i in $(seq 1 15); do
sleep 4; done`, a pause cut into pieces and no wait at all. Loops inside a carrier's payload (`ssh host 'until …'`)
are words to the outer tree and are not counted yet.

⚠ **`Write` found the `Page` fabrication again.** A redirect target the
reader cannot resolve — `"$out"`, or a bare name its path guard drops — leaves
no file on the step, so `cat > "$out" <<EOF` passed `Page`'s reads-only guard
and lifted as *"Show all of what it is given"*: a write read as a show. It now
lifts as a `Write` whose subject is a hole when the target expands, and refuses
as `UnreadSubject` when a literal name did not resolve. This needed the
flattened command to keep what the syntax tree already knew: which way a
redirection takes standard output (`shell::Stdout`) and whether each heredoc's
delimiter was quoted (`Simple::literal`).

⚠ **A shared guard belongs in ONE place.** `counted_subjects` (reads-only,
resolvable, one subject per operand) and `own_command` (the `xargs` refusal) were
five and three hand-copies. Every defect this document records was one site
missing a check the others had — and the `xargs` guard was absent from the git
family entirely, producing a FALSE LIFT: `git merge-base … | xargs git log -1`
read as the repository's latest commit when the commit came from the pipe.

⚠ **`Search` also found a fabrication in `Page`, which had shipped with it.** A
bare word is dropped by the level below rather than guessed at — `looks_like_path`
cannot tell `src` from a bare directory and says so — so `cat notes` lifted with
NO subjects, which is the shape a piped `… | cat` produces. The card would have
said *"Show all of what it is given"* about a file the text named outright.
Counting the operands is what tells the two apart, and both lenses now do
(`Why::UnreadSubject`, 1,031 rows). **A lens that reads subjects off the
accounts must also ask whether the accounts are as long as the argv** — silence
from the level below is not the same as absence in the text.
**Gate 4 is BUILT and points at concepts** — `concept-said`, joining 195,304
rows to the description their author wrote. No ask card renders a concept yet.

⚠ **Its finding is a LIMIT, not a pass.** On rows holding exactly one act the
author's verb agrees strongly — `Commit` 100% on four verbs (77 of 85 literally
"commit"), `List` 89%, `Status` 86%, `Page` and `Search` 76%. But `History`'s
top verb is **"check" (62 of 109), not any history word**: people run
`git log -1` to verify a commit landed. The concept says *"Show the last
commit"*; the author says *"Check the commit landed"*. Both are true and they
are different levels — **a single-command concept names the ACT, and the
description names the PURPOSE.** The "what was it FOR" this design opens with
is only partly answerable one command at a time; the rest lives in the episode.

⚠ **Two defects the instrument shipped with, both caught by reading its own
output, and both worth knowing before building another census.** It first
assigned each verb to the concept holding the MOST of it, so `Page` (63,864
rows) owned nearly every verb and `Search`'s own top verb `find` was reported as
a crossover — the instrument was measuring which concept is biggest, which was
already known. Ownership is by SHARE now. And it first tallied any row lifting
to exactly one CONCEPT, which is not the same as one ACT: `git add -A && git
status --short` was counted as a `Status` whose author said "Stage", because the
`git add` refused and the trailing `status` lifted. The description was being
matched against the least important thing in the row. Requiring one act took
`Page`'s concentration from 52% to 76%. Where a
step needs sizing, the instrument that sizes it is named — a count written here
would rot.
[execution-model.md](execution-model.md) governs the syntax underneath and
[reader.md](reader.md) the effects; both stand unchanged, and every decision
recorded there binds this layer too — soundness refused, outputs never
concretising subjects (memview#1078), no policy-refusal channel (memview#820).

## Purpose

[execution-model.md](execution-model.md) answers *what is this text*;
[reader.md](reader.md) answers *what did it touch*. Neither answers **what was
it for** — and that is the first thing a person says about any command.
`sed -n '1,40p' file` is a read of one path at L3 and *paging through a file*
to anybody watching; `until curl -s host; do sleep 5; done` is a loop over an
undetermined subject, and *waiting for a service to come up*.

The ambition, stated as a law rather than a wish: a **bidirectional,
semantically lossless transformation** between executable text and conceptual
structure. Lossless semantically, not syntactically — quoting, layout, and
ultimately *the choice of language* normalise away, and everything that decided
what happened to the world is carried.

## Decided — 2026-09-03, with the user

Four questions this design left open were answered before any of it was built:

- **The ask card is the first consumer.** Gates first, because the lens does
  not exist without them — but a verification-only loop is a gate with no
  product behind it. Approval today reads argv, which means approval reads
  *spelling*, and every payload trap in the corpus is a spelling that hides the
  act. The card must also render the honest miss — "no concept, here is the
  L2 reading" — which forces the no-absorption rule from the first screen.
  ⚠ **No product stands behind the lenses any more (2026-12-27).** What a person
  reads of a command is each of its commands in words
  ([evaluator.md](evaluator.md#in-words)): that says more of them, says nothing where an
  option is not known, and has nothing to lower. The sentences written here went with
  the list they stood on; `concept-report`, `concept-said` and `episode-report` still
  read the lenses.
- **Cross-language is the goal; the FIRST LENS is shell-only.**
  ⚠ **This said "cross-language from day one, because it is the cheaper
  option", and the measurement refuted the reason** (memview#1364, spiked
  2026-09-03). The merge one level down is real but it is thinner than this
  claimed: the shared type is `FileUse { path, write, reached }` — subject and
  direction — not `program.rs`. `python::record` takes `(call, value, write)`,
  so `re.sub`'s pattern and replacement are never extracted at all, and a
  `Rewrite` lifted from Python would have **nothing to compare against**.
  Cross-language first needs a parameter field on `program.rs` and work in both
  carried readers. Within the shell it IS free and is done from the start:
  `sed -i 's/a/b/' f` and `perl -pi -e 's/a/b/' f` measure to the identical
  `Op::Transform { program, in_place }`. The `Edit`-tool arm stays deferred —
  trivially a concept already, so it proves nothing about the lens.
- **The vocabulary is mined; the automation roadmap is the null hypothesis,
  never the seed.** Designed vocabularies lose to counted ones everywhere in
  this repository's record. The roadmap's use comes *after* the census: diff
  its target list against the mined ranking, and the disagreement is the
  finding — a roadmap item the corpus barely holds, or a top idiom no roadmap
  entry names.
- **Episode→script mining stays out of this round, and constrains it anyway.**
  Generating scripts from an ungated concept layer is the hand-waving the
  Ceiling section refuses. But recurrence detection later requires concept
  equality **up to holes** now — two `Rewrite`s of one file on different days
  must compare equal — so that `PartialEq` is a first-lens decision, not a
  second-programme feature.

Two further calls — what a dynamic resolver may read, and whose world it reads
— are decided where they bind, under *Reading is not running*.

## The tower

| | object | lift | lower |
| --- | --- | --- | --- |
| L0 | text — the corpus row | — | — |
| L1 | tree — `reader/src/syntax/` | parse | print, under the round-trip law |
| L2 | operations — `shell_ops::Op`, `program.rs` | classify | **none** |
| L3 | subjects — `shell_files`, `S ⊆ L` | resolve | **none** |
| L4 | concepts — **this design** | lift | lower |
| L5 | activity, episodes — `activity.rs`, `doing.rs` | classify | none, by design |

The evaluator ([evaluator.md](evaluator.md)) is not a level of this tower. It
takes L1's tree and L3's subjects and answers a different question — what the
files will hold — in a domain of its own, exact text or a finite set of texts,
with the file after the call as its judge. It sits beside the tower, and a
concept's predicted subjects (*What it buys*, below) are read from it.

L1 already has both directions and a law; everything above it is one-way today.
`activity.rs` says so about itself: *"deliberately lossy: an `Activity` cannot
be turned back into the command it came from, and is not meant to be."* That is
the line this design draws differently — between a **classification** (names a
kind) and a **representation** (carries enough to regenerate). L5 stays a
classification; L4 is the representation that was missing between them.

**The generalised round-trip law.** For the pair (lift, lower) at any level:

```
lift ∘ lower = id        lowering a concept and lifting the result is identity
lower ∘ lift ≠ id        permitted: the text normalises — layout, quoting,
                         and at L4 the SPELLING of the concept
```

The same shape as L1's law, in the vocabulary the bidirectional-transformation
literature calls a lens (get/put). And the same constraint carries up:
**"the tree is sufficient" becomes "the concept is sufficient"** — lowering
takes no text from the level below. A concept that can only be printed by
consulting the command it came from is not a concept yet; it is an annotation.

⚠ **The law cannot see a systematic mislift, and that is already known at L1.**
A wrong concept that lowers to text lifting back to the same wrong concept
satisfies the law perfectly. The gates generalise with it:

- **gate 1** — the law itself: `lift(lower(c)) = c` over every lifted corpus
  command.
- **gate 2** — the level below is the authority: `lower(lift(t))` must read at
  L2/L3 the same **effect** as `t` — the same files touched in the same
  directions, the same subjects, the same holes. The reader is to L4 what bash's
  own printer is to L1: an independent judge of the lowered form, and it already
  exists.
  ⚠ **The effect, NOT the `Op` variant — and `Page` is why** (2026-09-04).
  `head -5 f` is `Op::Read` and `sed -n '1,5p' f` is `Op::Transform` printing:
  one act, two operations. Holding the lowered form to variant equality would
  forbid exactly the cross-spelling unification the layer exists to make, so the
  authority is what the reader says was *touched*, not which arm it took. Where
  spellings happen to share an `Op` (`Rewrite`), variant equality holds for
  free; the gate does not demand it. `reader/tests/suite/concept.rs::read_as` is the
  judge.
- **gate 3** — is the lowered text valid at all: `bash -n`, unchanged, plus the
  PATH-shim oracle on fixtures (`reader/tests/suite/oracle.rs`) for semantics.
- **gate 4** — the author's own statement, below: a lift that contradicts the
  recorded description is a finding about one of them.

## Language choice is spelling

At L1, `'a'` = `"a"` = `a` — one tree, quoting derived at print time. At L4:

```
sed -i 's/a/b/' f
perl -pi -e 's/a/b/' f
python3 - <<PY … Path('f').write_text(re.sub('a','b', …)) … PY
Edit tool: {file_path: f, old_string: a, new_string: b}
```

one concept — `Rewrite { subject: f, substitution: s/a/b/ }` — four spellings.
The reader already reads all four into the same L3 effect (the `perl -pi`
correction alone moved thousands of uses from read to write; reader.md records
it), so the equivalence is not speculative: it is what the effect layer
already asserts. The concept's printer picks the canonical spelling the way
L1's printer picks canonical quoting, and the original language survives as
provenance, not as structure.

⚠ **This is where the tool calls join.** Two thirds of the fleet's file changes
never pass through `Write`/`Edit` (the measurement that started the reader);
the whole apparatus since has been making shell edits as visible as tool edits.
At L4 the distinction inverts and disappears: an `Edit` call **is** a concept
stated directly — the tool input is already typed, already parametrised,
already invertible. Lifting Bash meets the tool calls at the level where they
were always the same thing, and `doing.rs` — which already merged them into one
timeline — is the precedent.

## What a concept is

Typed, parametrised, invertible. The parameters take the value domain the
reader already has — exact, located language (`S ⊆ L` with a locus), or a
hole — so a concept inherits precision instead of flattening it:

```
Rewrite  { subjects, substitution }         BUILT — sed -i / perl -pi
Page     { subjects, range }                BUILT — head / tail / cat / sed -n
Search   { subjects, pattern, fold_case,    BUILT — grep / egrep / fgrep
           descend }
List     { loci, descend, hidden }          BUILT — ls
History  { count, from, paths }             BUILT — git log
Status   { paths }                          BUILT — git status
Stage    { subjects, all }                  BUILT — git add
Commit   { message, amend, no_verify }      BUILT — git commit
Poll     { probe, until, every, bound }     BUILT — until/while …; do sleep N; done,
                                            and for i in $(seq 1 N) … && break
Glance   { repo }                           git log --oneline -N && git status
Probe    { question, subjects }             the compound inspect-several-things
                                            command with echo "---" separators
```

⚠ **`Page`'s range is `First(n)` / `Last(n)` / `Lines(a,b)` / `All`, not a raw
line-pair** — the shapes the corpus spells, so `head -5` and `sed -n '1,5p'`
lift equal and a byte count or a `tail -f` refuse rather than flatten. The
seeds below `Page` stay hunches until the episode census ranks them: `Poll` and
`Glance` need a key spanning more than one step (the single-step census found
their constituents scattered across steps), and `episode-report` is that key
(*The fifth instrument*, below) — its first run found `Poll` as the same
`grep -q` on the same file repeated, not as a loop node — the loop unrolled,
which `concept::poll` now reads off the node itself.

⚠ **`Search` carries only what changes WHICH LINES COME BACK**, and the line
between that and spelling is where the design is. `-n` numbers the same lines
and normalises away; the dialect does not, because `a|b` is three characters to
basic grep and an alternation to `-E` — measured, both — so a concept that
dropped it would lower to a command matching different text. `-i` and `-r` are
carried for the same reason, and `-r` twice over: `grep pattern dir/` without it
is an error, so a concept that lost it would lower to a command that fails.

⚠ **A concept must say what APPROVAL needs, and two git ones prove it.**
`Stage` says *stage*, never *write* — the level below is explicit that `git add`
changes no file, and a card reading it as a write would be wrong about the one
thing approval is for. `Commit` names `--no-verify` outright (*"SKIPPING the
pre-commit gate"*) because that is precisely what a tidy summary would drop and
an approver most needs told. Neither is decoration; both are the product.

⚠ **A commit message from `-F` is a HOLE, not an empty message** — 2,972 of
10,758 commit steps take that route, usually `-F -` from stdin. It lowers back
to `-F -`, never to `-m ''`, because an empty message is a different commit.
The same distinction `Rewrite` draws for `sed -i -f fix.sed`.

⚠ **`History` is the first concept whose subject is not a FILE, and it carries
no repository.** A repo is context the way a working directory is: `git log -3`
names nothing, and the `-C` that could name one is a location. So two logs of the
same shape in different repos are the SAME concept — which is what recurrence
detection needs, and what a repo field would have destroyed.

⚠ **And its count is `Option`, where `Page`'s is not.** `head f` shows ten lines
by POSIX, a documented fact the concept may carry; `git log` with no count is
unbounded, so a number here would be invented. The two look alike and are not:
one is reading a default, the other is writing one.

⚠ **`List` is `ls` and NOT `find`, and the census decided that too.** `find`'s
operands are a predicate expression — 1,277 rows use `-o`, 1,242 `-not`, 281
`-prune` — so a `matching` field cannot hold it, and keeping only the `-name`
value would claim a NARROWER walk than the command made. That is a false lower
bound, the direction refused everywhere else here, so `find` is turned away
whole (`Why::Predicate`) until a concept exists that can carry a predicate.

⚠ **And bare `ls` refuses rather than lifting with an empty locus.** It
enumerates the working directory — a real subject the text never wrote — and
writing it in would be the same fabrication `Page` shipped. It gets its own
`Why::ImplicitLocus` rather than reusing `UnreadSubject`, because "the text
named something nothing resolved" and "the text named nothing and meant here"
are different failures with different fixes.

⚠ **Everything that answers a DIFFERENT QUESTION about the same scan refuses by
name, and the census sizes each one** — `-c` counts (a number), `-l` names the
files, `-q` returns an exit status and prints nothing, `-o` prints the fragment
rather than the line, `-v` returns the complement, `-A`/`-B`/`-C` return the
neighbours. That is 46,000 rows held back on purpose. Each is a lens somebody
can build with a row count already attached, which is the point of refusing by
name rather than flattening: the alternative would have `Search` claim lines
its command never printed.

The vocabulary is **mined, not designed** — the census below ranks what the
corpus actually holds, and the seeds above are shapes reader.md already tallies
as idioms. A concept is admitted the way a construct was at L1: biggest first,
refused by name until built.

⚠ **A catch-all concept is the absorbing parser, one level up.** `Run { argv }`
covering everything unrecognised would take the lift rate to 100% on day one
and mean nothing — the L4 spelling of "coverage starts low on purpose". A
command with no concept stays an L2/L3 leaf, embedded in the concept stream the
way an unknown verb stays counted: **named / described / counted**, the
three-part artefact at every level.

⚠ **A lift rate is not understanding.** One `Poll` concept can swallow
thousands of commands while its `probe` parameter — the half a person would ask
about — goes unread. The depth measure from
[execution-model.md](execution-model.md) applies unchanged: report per command,
per byte, per node, and share descended.

**Recognition is a separate pass, exactly as Embedding is** — improving a
recognition rule must change no tree and no operation, because a recogniser
folded into the layer below makes every improvement above reshape the record
beneath it.

⚠ **But it does NOT attach to "a pure L2 reading", which is what this said, and
no seed concept's parameters survive there** (memview#1364, measured). The
projection drops flags by construction: `Op::Read` keeps paths only, so
`head -5 f` and `cat f` are one key and `Page`'s range is gone; `Verb::Fetch`
loses its URL; `find . -name '*.ts'` is `Op::Nothing` outright. Even `Glance`
fails — `GitOp::Other { subcommand }` carries no path, and the repository comes
from the working directory.

**The attach point is [`shell_files::Step`]**, the one place a command and its
reading are both in hand: post-expansion `argv` beside `op`, `cwd`, `host`,
`reached`, and the resolved / `bounded` / `located` subjects. That is not a
debug path: the index and the page of what was done are built from it. The
separation survives intact: `Step` is still below recognition, and a concept is
still a function of it.

## The corpus is self-labelling at this level too

Every `Bash` tool call carries a `description` — a stated intent beside the
command, written at generation time by an author who did not know a lifter
would ever read it. Mined 2026-09-03 by `bash-corpus --said`: of 197,126 calls
across 1,280 transcripts, **187,701 said what they were for (95.2%)**, median
33 characters and never more than one line.

⚠ **A six-transcript sample had said 97.6%, and the whole corpus says 95.2%.**
Nothing changed but the denominator — read the figure off a run, never off this
paragraph. The corpus row (`{at, cmd, cwd, ran}`) does not carry the intent:
`--said` writes a second file, joined on `(at, cmd)`, and `bash-corpus.rs` says
why the boundary is two files rather than one row.

That is a parallel corpus of (command, stated intent) pairs, and it is to L4
what `declare -f` is to L1: an independent second reading of the same text,
produced by something that is not this code. Two uses, in order of trust:

- **calibration** — cluster descriptions over lifted concepts; a concept whose
  descriptions scatter is mis-cut, and vocabulary the descriptions use that no
  concept covers is the queue, ranked.
- **adjudication** — a lift that contradicts its description is a finding.
  ⚠ **About one of them, not automatically the lift**: the description is a
  claim by the same author, and the fleet already knows intent and outcome
  drift (the console reports intent, not outcome — the agent-console docs carry
  that lesson). Where they disagree, the effects at L2/L3 are the tie-breaker;
  a description the effects refute is itself worth surfacing, at scale, as
  *what the fleet says it does versus what it does*.

## Holes are carried, never filled

The reader's floor is `program::Why::Outside` — a value that never was in the
text, counted by the permanent census (`python-report --why`). Concepts inherit
those holes as **parameters**: lifting `Rewrite { subject: hole }` then
lowering yields a command over the same hole, and the losslessness claim is
exactly that — *the same holes*, not fewer.

Two standing decisions bound this from both sides:

- **memview#1078, decided against:** transcript output does not concretise an
  abstract subject; that half is inference and the reader refuses to guess.
  Concepts do not reopen it.
- **No ⊤** (reader.md, *Why this is not sound abstract interpretation*): a
  concept over an unknowable parameter carries the hole; it does not widen to
  "rewrites anything".

⚠ **Concept parameters hold verbatim fragments — a substitution program, a
probe — and the artefact boundary already has a place for that.** `doing.rs`'s
rule is derived-never-verbatim, and it stays; `effects.json` is where verbatim
text lives. Concept artefacts sit on the effects side of that line, never in
`agents.json`.

## Static and dynamic inference

Two kinds of inference, one structure.

- **Static** — the structure from the text alone: the concept, its parameters,
  its holes. What a command *is*. This is the lift; it is history's only
  option and the present's floor, and L1–L4 are static by construction —
  `reader` touches no filesystem, and that property is load-bearing.
- **Dynamic** — the same structure with its holes read off the world at a
  moment `t`. What a command *does, here, now*. Not a second representation
  and not a second reader: a **substitution of read facts into static holes**,
  each fact carrying what was read and when, so a resolved prediction is an
  auditable claim rather than an opinion.

Past and future are one object with a different `t` (reader.md). History's `t`
is gone, so the honest answer there is the *space* a subject lives in — `S ⊆ L`
at a locus. For a command about to run, `t` is now and the world is readable:

| static leaves | dynamic reads | becomes |
| --- | --- | --- |
| `⟦*.log⟧ = S ⊆ L(*.log)` | the directory, now | `S = L ∩ Files(D, now)` — exact, one `readdir` |
| `$VAR`, `$TMPDIR` | the session's environment | the value |
| `[ -f x ]`, a `case` arm | the filesystem | *sometimes* collapses to *will* / *will not* |
| a relative path against the session's cwd | the live cwd | an absolute path — ⚠ a computed `cd $FOO` target is the env row or a hole, not this one |
| `Why::Outside` — stdin, a parameter | — | **stays a hole.** The system does not know what a person will type. |

⚠ **The reader's floor is the present's floor too.** A prediction that resolved
`Why::Outside` would be inventing the future — the same error, one `t` forward,
as concretising the past that #1078 refused.

⚠ **A read fact ages the moment it is read.** The world can move between
`t_read` and the run — another session, a nightly, the command above this one —
so the gap between them is history's missing `t` in miniature. A resolved
prediction is therefore **stamped, never cached**: resolved at ask time, shown,
and discarded; a stale prediction re-reads rather than re-serves.

⚠ **Every approved run grades its own prediction, for free.** The transcript
records what came back; the static reader reads what the command did; diffing
that against the resolved prediction is execution-model.md's "diffing the two
is the point", automated per run. The resolver thereby builds its own
validation corpus out of ordinary use — mispredictions arrive ranked, exactly
as refusals do at every other layer.

### Reading is not running

**The line, and it is absolute: a resolver reads facts the system exposes and
never executes any part of the command to learn what it does.** A `readdir`, an
environment lookup, a `stat` read state that exists; running the command is the
thing prediction exists to precede. Two consequences, decided here (2026-09-03,
revisable only by a measurement, not by convenience):

- **`$(…)` is a hole unless the program inside it is followed.** It cannot
  be statically proven side-effect-free — `$(git rev-parse HEAD)` and
  `$(rm -rf x && echo done)` are one shape — and an allowlist of "provably
  pure" spellings is a boundary that rots. ⚠ **This said "stays a hole,
  revisable only by a measurement", and it was revised by construction
  instead** when the evaluator was built: a `$( )` is followed as a subshell
  under the same rules as any other command ([evaluator.md](evaluator.md),
  *Variables and expansions*), so `$(basename "$f")` has a value because
  `basename` is modelled in Rust, and `$(git rev-parse HEAD)` withdraws what
  came before it because `git` is not. That is not an allowlist of spellings;
  it is the one set of programs the evaluator follows anywhere, applied inside
  a word.
- **The world read is the one the command will see.** The session's cwd, the
  session's environment, this machine's filesystem. A command under `ssh` runs
  in a world this resolver must not pretend to have read — remote prediction
  stays static, holes and all, the same rule that files remote paths against
  the machine instead of guessing locally.

### Where it lives

The evaluator is in `reader/src/predict/`, a pure function whose only
window on the world is the `Sight` it is handed ([evaluator.md](evaluator.md),
*Sight*); the console, which already holds read access to the root-of-truth
Mac and already carries the ask card, answers that `Sight` from disk and reads
the files again after the call. ⚠ **This said the console is the resolver, and
it is half of one**: the reads are the console's, the evaluation is the
reader's, and `reader` stays filesystem-blind as reader.md wrote down before
this layer existed: *"it must live above this library — `reader` touches no
filesystem, and that property is worth more than the convenience."* The
property held by making the filesystem an argument, not by moving the
evaluation out.

Both arms are falsifiable by the instrument that exists.
`reader/tests/suite/oracle.rs` runs fixtures for real under PATH shims and asserts
`S ⊆ L`; a dynamic resolution claims the stronger `S = L ∩ Files(D, t)`, which
the same shim refutes or confirms exactly. Sound-but-unfalsifiable is what this
design refuses at every level; the dynamic arm is *more* checkable than the
static one, not less.

### Why the corpus permits this

Model-written code is legible in a way human-tuned shell is not, and the
evidence is already tallied: one obvious operation per command (`sed` is a
pager in 96.5% of its runs — shell-files prints it), the plain spelling over
the clever one, and a stated intent beside nearly every call (the description
corpus, above). A human writes for their own fingers; the model writes as if
someone will read it, because something now does. Lifting arbitrary shell is a
research programme — lifting *this* corpus is engineering, and the census, not
optimism, is what says so: run it, and the concept queue either drains the way
the construct queue did, or the claim dies by the numbers.

### What the first lens found — a described subject cannot be lowered

⚠ **`Rewrite` is built (`reader/src/concept.rs`, 2026-09-03) and the law holds
over named subjects and holes only.** The middle of the three-part artefact —
`Bounded`, a glob's language, and `Located`, a locus — **cannot be lowered at
all**, and that is a fact about concepts rather than a gap in this one.

Measured: lowering `⟦/home/…/*.ts⟧` writes the pattern into an operand
position, and a pattern in an operand position **is a resolved path** to the
reader below, so it lifts back as `Named`. The round trip silently promotes a
described middle into a **false lower bound** — the fabrication direction this
whole tower refuses. The language came from a *loop*, and a loop is not what a
single-command concept lowers to.

So the lens refuses those steps by name and they stay counted L2/L3 leaves.
**Lowering is where the reader's precision has to be paid for**: `S ⊆ L` is
falsifiable because an oracle can run the loop, and a concept that flattens it
to one command has thrown that away.

⚠ **This said a loop-lowering `Rewrite` was "the next thing this vocabulary
needs", and the census killed it the day after it was written.** The described
refusal holds **3 steps of 1.7M** (concept-report, 2026-09-04) — the figure
that sized the decision, kept because it did. A real shape question, with no
corpus behind it: build nothing until a census says otherwise.

⚠ **The hole's spelling is load-bearing and the obvious one fails the law.** A
hole lowered as `?` vanishes: it carries no `/` and no extension, the path guard
refuses it, and the lowered form claims a rewrite of nothing. It lowers as an
unexpanded variable, which is what a hole *is* — a value from outside the text —
and reads back as one. An earlier note here said the lowered form was "text a
shell would not run, and meant not to be"; that contradicted gate 3, which
requires valid shell, and the law refuted it.

## What it buys

Ordered by how directly the evidence supports it:

1. **Prediction a person can approve — the declared first consumer, above.**
   Past and future are the same object with a different `t` (reader.md). Lift
   a command *before* it runs and the ask card can say what it is — the
   concept — and what it will touch — the predicted subjects. Approval today
   reads argv; a lifted ask reads *"Rewrite src/geo/velocity.ts in place"*
   with the L3 prediction beside it. And the description arrives in the same
   tool call, so gate 4 runs *before* approval: model-stated intent, lifted
   concept, and predicted subjects side by side, with any disagreement on the
   card rather than in a post-mortem.
2. **Search in concept space.** *Every poll loop in fleet history; every
   in-place rewrite of gate.json; every glance at this repo* — questions the
   flat index cannot ask and the concept stream answers by construction.
3. **Diff said against did, at scale.** Gate 4 run over history: where
   descriptions and lifts disagree, ranked. Free once both exist.
4. **Automation mining.** A concept sequence that recurs across episodes is a
   candidate program; lowering it with its holes as parameters is a script
   drafted from history. That queue feeds the fleet's standing programme of
   moving work off ad-hoc shell onto committed, typed tools — with counts
   instead of intuition deciding what is worth committing.

## Ceiling

How ambitious can this be? The honest ceiling, top down:

- **The whole transcript as one typed stream.** Bash calls, tool calls, and
  carried programs lift into one concept vocabulary; sessions become programs
  in it, with observed episode boundaries as block structure. L5's episodes
  stop being rows about work and start being *bodies of it*.
- **Episodes lower to parametrised scripts.** The generalised law makes this
  checkable rather than generative hand-waving: a lowered episode must lift
  back to the same concepts, read at L2/L3 to the same effects, and pass the
  shim oracle on fixtures.
- **The floor is named and does not move.** `Why::Outside` at L3, the
  no-concept remainder at L4, and holes carried through every lowering. A
  claim of losslessness is falsifiable at every level because each level has
  an independent judge — which is the property the whole tower is built to
  keep, and the reason "semantically lossless" can be a law here rather than
  a slogan.

## Method

Unchanged from the two layers below, restated once:

1. **Census first.** Rank what the corpus holds; the seeds above are hunches
   until the instrument prints them.
2. **Refuse by name.** The ranked refusals are the queue; the tail is counted.
3. **Ablate.** Undo the rule; the test must fail.
4. **Make the census permanent from the first build.** #1142 rebuilt three
   temporary inventories before keying misses by reason; the concept layer
   starts with its `Why` field, not with probes.
5. **No invented test input.** The corpus is the suite; fixtures exist for the
   semantics oracle only.

## The instruments

1. ✅ **Description mining — BUILT 2026-09-03.** `bash-corpus --said <path>`
   writes the parallel corpus; `said-report` reads it against `Activity`.
   ⚠ **The stated reason for a separate file was wrong** — memview#1130's
   duplicated era died with `~/.claude/corpus/` on 2026-08-29 and constrains
   nothing. The reason that survives is a boundary: prose is a CLAIM, the
   corpus row is a record of what ran, and two files make "no reader consults
   the intent" structural instead of a matter of discipline. `bash-corpus.rs`
   carries it.

   **The zeroth lift-check found a defect on its first run, and it was in
   `activity.rs`.** The `edit` kind's commonest stated intents were *read*,
   *check*, *find* and *list*; sampling showed `ls -la x 2>/dev/null`. A
   redirect to `/dev/null` was being read as a file change, which
   `shell_ops::resolve` has always refused for the file index — so the two
   dimensions disagreed and neither could see it alone. Corpus of that day:
   `edit` **229,492 → 41,113**, and all 188,379 reappear under another kind or
   on the worklist, balanced to the unit.

   ⚠ **And the instrument's own first answer needs reading with care.** A first
   word is not a concept: *check* heads seven of the twelve kinds, so the head
   of each kind's vocabulary is concentrated without being **discriminative**.
   Ranking a kind's words by how much they exceed their corpus-wide rate is the
   measure that would say something, and it is not built — the top-4 share this
   prints is a shape to look at, never a score.
2. ✅ **Concept census — BUILT 2026-09-04.** `concept-report` reads every step
   through `concept::lift` and files each exactly once — lifted, refused by
   name (`Why`), or queued by shape — balanced to the unit. ⚠ **NOT over `Op`
   sequences, which is what this first said and is refuted** (memview#1364):
   `reading.rs::naming` maps variants 1:1 onto display strings, so a census
   keyed on the variant would **rediscover its own input and read as success**
   — [[feedback_agreement_with_the_expected_answer_is_not_corroboration]],
   caught before it was built. The key is the operation's phrase **plus the
   unwrapped command, its subcommand, and its flags with values abstracted**,
   at `Step`; which flags a given concept needs falls out of it.

   ⚠ **The rank uses rows, and the first run showed why.** The reader unrolls
   loops, so a step count weights a shape by iterations run — `break` was
   112,816 steps out of at most 4,238 rows that mention it. A vocabulary is
   mined from what an author reaches for, so a shape counts once per row; the
   step count stays beside it as execution mass.

   **What it ranked** (read the figures off a run, not off this list):
   - **`Page` was the queue's head by a distance, and is now lens 2 (BUILT
     2026-09-04).** `head -N`, `tail -N`, `cat`, bare `head`, plus the whole
     not-in-place `sed -n` pool — each shape alone held more rows than every
     lifted `Rewrite` combined. Building it took the lift rate to 13.06% of
     steps: one census-ranked lens against `Rewrite`'s 0.18%. The doc's
     suspicion became a count, and the count chose the work.
   - **The loop-lowering `Rewrite` is dead on arrival** — see the lens section
     above: 3 steps.
   - **A step is the wrong unit for the compound seeds.** `Poll` appears only
     as its scattered constituents — `sleep`, `break`, `seq`, `[` — and
     `Glance` as separate `git log --oneline -N` and `git status` rows, both
     high in the ranking. A concept whose body is a loop or a chain needs a
     key spanning more than one step; instrument 5 is that key.
   - `cd` and `echo` top the raw ranking and are context and narration rather
     than acts — what a concept vocabulary should do with them is an open
     question, not a queue entry.

   **Its second run found a defect a layer below** — the same way instrument
   1's first run found `activity.rs` reading `2>/dev/null` as an edit. The
   first lifted witness was `perl -Itest/lib -e '…'`: `in_place` was detected
   by `contains('i')` over the whole word, so the `i` in `lib` — a character
   of `-I`'s attached *value* — marked a file the command read as one it
   rewrote. Fixed in `shell_ops::spells_in_place`, which ends a cluster where
   a value-taking flag starts, using the verb's own `valued` list.
3. ✅ **The first lens — `Rewrite`, shell-only — BUILT 2026-09-03**
   (`reader/src/concept.rs`; the findings live under *What the first lens
   found*, above). Measured rather than chosen:
   `sed -i 's/a/b/' f` and `perl -pi -e 's/a/b/' f` both reach
   `Op::Transform { program: "s/a/b/", in_place: true }`, so two spellings meet
   in one key and acceptance test 1 has something real to assert. `Page` was
   the intuitive first pick and is the wrong one — `Op::Read` keeps only paths,
   so its range must come from `Step.argv`.

   ⚠ **One prerequisite, and the obvious version of it fails the build.**
   `Verb` and `verb()` are private, and making `Verb` public emits
   `private_interfaces` (its variants carry `Flags`), which under `-D warnings`
   is a failure. A payload-free discriminant beside `verb()` is the way.
   `unwrap_command` and `basename` are already public and both needed: a
   `Step`'s argv keeps its wrappers, so `sudo rm x` must be unwrapped before
   the verb is asked for.

   Build lift, lower, and
   all four gates over it; ablate. One concept end-to-end proves the tower's
   plumbing the way round 1's 42.5% proved the grammar's — the rate is
   irrelevant, the law holding is the point. Two acceptance tests come from
   the decisions above: the concept must lift from at least two languages'
   spellings and compare equal, and two occurrences differing only in their
   holes must compare equal — the equality recurrence detection will later
   stand on.
4. ✅ **The second lens — `Page`, shell-only — BUILT 2026-09-04**, chosen by
   the census rather than by the intuition that first named it. Its price was
   gate 2's recast: `head -5 f` and `sed -n '1,5p' f` are one act at two `Op`
   variants, so the level-below authority had to become the *effect* reading,
   not the variant (see gate 2, above). The range lives in `Step.argv` because
   the projection drops it, and the accepted shapes — `First` / `Last` /
   `Lines` / `All` — are the ones the corpus spells; `head -c`, `tail -f`,
   `tail -n +N`, a `$`-address, `cat -n`, `wc`, a redirect and `xargs` all
   refuse by name rather than mis-lift. The lift rate went 0.18% → 13.06% of
   steps. Its build repeated instrument 2's lesson — the first lifted witness
   exposed the `-I`-value defect in the layer below (see instrument 2).
5. ✅ **The fifth instrument — the episode census — BUILT 2026-10-05.**
   `reader/src/episode.rs` is the key and `episode-report` the census:

   ```sh
   cargo run --release -p reader --bin episode-report -- <corpus.jsonl> <said.jsonl> [--n 3] [--show 25]
   ```

   The corpus must carry `session` and `turn` — `bash-corpus` stamps every
   row with its transcript and the count of distinct prompts above it since
   2026-10-05, so the calls one instruction produced share a pair. That is the
   episode as `doing.rs` observes it, bracketed by the user's turns and never
   inferred from a gap; a corpus without the stamp is refused, not read as one
   long episode. The frozen 2026-09-05 baseline has no stamp, so every figure
   below is against a corpus mined 2026-10-05 (295,208 calls, 29,648
   episodes, median 5 calls each), kept at
   `/Volumes/Backup/cache/memview/` beside the run's output.

   **The key.** A call's steps become tokens — the concept a step lifted to,
   or `concept::shape`'s queue key where none did, so the sequence is TOTAL and
   an unlifted act sits in it by name rather than being skipped (which would
   read `Page | cargo test | Commit` as `Page | Commit`). A gram is a run of
   consecutive tokens, within and across calls, with its subjects abstracted
   to their IDENTITY — the first distinct path in the gram is `A`, the next
   `B` — so `Rewrite(f); Page(f)` on two days over two files is one key and
   `Rewrite(f); Page(g)` is another: concept equality up to holes, extended to
   the relation between steps. A call boundary is in the key (`;` within a
   call, `|` across), because the two have one description and two. Counted
   once per EPISODE, the row rule one level up. ⚠ **The key is independent of
   the descriptions**, which are the witness; an instrument whose key was
   built from them would rediscover its own input, the trap instrument 2 was
   built around.

   ⚠ **Its first run found a defect in its own unit, and the fix is a rule
   about pipelines.** A subjectless `Page` headed every table and
   `Search(A) ; Page` out-ranked `Search(A)`: 117,217 corpus rows end in a pipe
   to a bare pager, and `grep x f | head` is one act, the pager being how its
   product is shown. So a stream act that follows another act in the same call
   folds into it — a pager silently, any other (`| wc -l`, `| grep -v`,
   `| sed`) as a `+` suffix, since a count or a filtered subset is a different
   product. Measured, both arms: acts 1,230,321 → 860,159, the folded 370,162
   counted beside them, and `Search(A) ; Page` gone.

   ⚠ **Its second run found the next one, and it is a fact about
   [`Op::Nothing`].** 10,607 episodes still held a bare `Page`, and `--sample
   Page` showed every one fed by a program that touches no file — `kubectl get
   pods | head`, `task --help | head`, `gh run list | head`, `cargo build 2>&1
   | tail`. To the reader those are "nothing with files", which the first rule
   had read as *not an act*, so the pager had nothing to fold into. They are
   acts, and the author describes them; `cd`, `echo`, `sleep` are the
   furniture. The reader cannot tell the two apart, so the WORD does
   (`episode::CONTEXT`), and a loop's head and `seq` went onto that list on the
   third run (7,290 and 2,043 episodes) with `tr`, `sort`, `cut` and the other
   file-less filters folding as stream acts (`episode::FILTERS`). Bare `Page`
   is at 2,172 episodes; the no-file acts now rank by their own vocabulary,
   which is as concentrated as any lens's — `task add` says **file 91%**,
   `task done` close 44%, and `kill -0`, `ps -p`, `pgrep -f`, `gh run --json`,
   `systemctl is-active` all say **wait** (71–84%): one purpose, six
   spellings, no file. That is the `Poll` vocabulary the roadmap guessed at,
   counted.

   **What it found — gate 4's limit, measured.** The column beside each gram
   is the author's leading verb on the call its last act came from, and beside
   that the same tally for that act ALONE. Within one call (`;`) the sentence
   covers the whole gram, so only the across-call rows (`|`) are a clean test:
   a sentence written for the later call alone, sharpened by what came before.
   Read off the 2026-10-05 run (re-run it; these rot):

   - `Search(A) | Page(A)` says **read 81%** where `Page(A)` alone says read
     45%; with a third `Page(A)`, 90%. The file found is the file read.
   - `Commit ; History` says commit 78% where `History` alone splits
     commit 25% / wait 18% / check 17%; `Page(A) ; History` says **wait 37%**
     — the gate's log tailed, then `git log -1`: *wait for the gate, check it
     landed*. `History`'s "wait", which gate 4 could not place, is the commit
     gate.
   - `History ; Status ; git push` says **verify 41% / confirm 29%** — a verb
     that is neither act's own (`History` alone: commit; `git push` alone:
     push 44%). **A purpose word that belongs to no single act and to the
     sequence** is the strongest form of the finding, and the shape the
     episode layer lifts that no lens can.
   - `Page(A) | python3(A)` (2,028 episodes) says add 19% / fix 10%: read a
     file, then edit THAT file with a heredoc — the cross-language `Rewrite`
     this design wanted and refused for want of a parameter field, visible as
     a relation (`A` = `A`) before any parameter is extracted.
   - `grep -q(A) ; grep -q(A) ; grep -q(A)` says **wait 75%**, 56,480 calls in
     456 episodes: `until grep -q … ; do sleep; done` unrolled. `Poll` is the
     same act on the same subject repeated, found by the identity letters with
     no loop node — the "needs node identity" blocker in memview#1364 was
     wrong. `Page ; Page ; Page` (wait 23%, watch 19%) is its `tail` spelling.
   - `copy · cp(A,B)` alone says **ablate 27%**, restore 7%: the ablation
     idiom, a copy aside, is a concept the corpus names that no roadmap entry
     does.

   ⚠ **The first word is crude and this instrument copies, not shares, it**
   (`said-report` and `concept-said` each own the question at their level),
   and a 2% "the" in one row shows the cost. It CHECKS a vocabulary. And a
   1-gram's verb is against every call holding that act, where a gram's is
   against the calls ending on it; the two columns are the same quantity at
   two depths, and reading a difference between them as sharpening assumes
   the predecessor is the only thing that changed.
