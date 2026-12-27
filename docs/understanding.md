# Understanding a command

The ways tried to say, in a higher form, what a command does: what each could and could
not do, and what holds whichever is taken.

The aim is the user's (2026-09-03): a translation both ways, lossless in meaning, between
what a model runs and a structure above it. One structure whatever the language, so that
what is being changed can be seen, in history and in what is about to run.

## The ways, measured

On the 6,133 project files that commands of December 2026 changed, from the text of the
command alone. What was improved on the way was chosen from November.

|                                                                                                         | changes described exactly | committed files rebuilt from the commands |
| ------------------------------------------------------------------------------------------------------- | ------------------------- | ----------------------------------------- |
| **lenses**: a command matched to one of eleven hand-made concepts, each one writable back as a command   | 13.9%                     | 6.5%                                      |
| the [evaluator](evaluator.md), refusing what depends on a file it is not shown                          | 5.4%                      | 4.4%                                      |
| the evaluator [describing it](evaluator.md#a-file-it-is-not-shown) by what is done to its old text       | 63.9%                     | 35.8%                                     |

- The third, measured as a prototype and built since, was right in 4,508 of 4,510 changes
  held against the evaluator that is shown the file, and in 4,352 of 4,374 held against the
  disk. 3,194 of them, written back as steps and run by the real Python, sed and perl, gave
  the same text each time.
- A dozen operations say all of those changes, whatever language made them. In 72% the
  only kind of edit is one passage replaced by another.

So the lenses (2026-09-03 to 2026-12-27) are gone. They read the form of one command.
Most edits are small Python programs, of which they could say nothing; and each had to
hold enough to write its command back, so what it could not hold exactly it left out:
`find`, `grep -v`, `ls -l`. Nothing but their tests ever wrote one back. What a person
reads of a command is said in words instead ([evaluator.md](evaluator.md#in-words)).

## What holds whichever is taken

- **A command names the act; its purpose is elsewhere.** `git log -1` shows the last
  commit, and the word its authors use most is _check_: did it land? The purpose is in
  the title the author gave the call and in the calls around it. A file searched and then
  shown is called _read_ 81% of the time, one only shown 45%.
- **Refuse by name, and count the refusals.** They are the list of what to build next. A
  rule that takes everything covers 100% and means nothing.
- **Silence from the layer below is not absence.** `cat notes` lost its operand to the
  path guard, and read as a `cat` of its input.
- **A law that a thing satisfies while it is wrong needs a witness from outside.** Every
  lens could be turned there and back, the wrong ones too. The witnesses that found the
  errors were the file on disk, the shell itself, and the author's description of the call.
- **Count calls, not steps.** An unrolled loop weighs a shape by how often it ran.
- **Touching no file is not doing nothing.** `a=$(task add …)` changes something, and so
  does `rm` on a phone. A command only looks where each of its steps is known to, the
  hidden ones too: a third of December's.

## Not worth building, measured

- **Scripts out of habits.** Of December's commands 78% had been run before, by their
  meaning. Runs of three or more that come back are 4% of them, nearly all of it stage,
  commit and push.
- **More lenses.** After eleven, 70% of the steps that were left touched no file.
- **A sound over-approximation**:
  [reader.md](reader.md#why-this-is-not-sound-abstract-interpretation).
