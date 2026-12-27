//! Which command of a call printed which lines.

use reader::predict::{Files, acts};
use reader::screen::{Block, split};

const HOME: &str = "/home/me";

fn files(known: &[(&str, &str)]) -> Files {
    let there = known.iter();
    there
        .map(|(path, text)| (path.to_string(), Some(text.to_string())))
        .collect()
}

/// The call as a terminal would show it: each command with what it printed under it.
/// `≈` is in front of lines that are only likely its own, and commands that cannot be
/// told apart are above their lines together.
fn drawn_with(known: &Files, script: &str, printed: &str, ok: Option<bool>) -> String {
    let tree = reader::syntax::parse(script).expect("parses");
    let acts = acts(&tree, script, "/repo", HOME, known);
    let lines: Vec<&str> = printed.lines().collect();
    let mut out = Vec::new();
    for block in split(&acts, &lines, ok) {
        for act in &acts[block.acts] {
            let host = act.host.as_ref().map(|host| format!("{host} "));
            out.push(format!("{}$ {}", host.unwrap_or_default(), act.command));
        }
        let mark = if block.sure { "" } else { "≈ " };
        out.extend(
            lines[block.lines]
                .iter()
                .map(|line| format!("{mark}{line}")),
        );
    }
    out.join("\n")
}

fn drawn(script: &str, printed: &str) -> String {
    drawn_with(&Files::new(), script, printed, Some(true))
}

#[test]
fn what_a_label_says_is_between_two_commands_is() {
    assert_eq!(
        drawn(
            "cd /repo && cat a; echo \"--- b\"; cat b",
            "one\ntwo\n--- b\nthree"
        ),
        "$ cd /repo\n$ cat a\none\ntwo\n$ echo \"--- b\"\n--- b\n$ cat b\nthree"
    );
}

/// A loop over words the text gives is as many commands as it runs.
#[test]
fn a_loop_is_drawn_as_it_ran() {
    assert_eq!(
        drawn(
            "for f in a b; do echo \"== $f\"; LANG=$f wc -l < $f; done; echo \"rc=$?\"",
            "== a\n      12\n== b\n       3\nrc=0"
        ),
        "$ echo \"== a\"\n== a\n$ LANG=a wc -l < a\n      12\n$ echo \"== b\"\n== b\n$ LANG=b wc -l < b\n       3\n$ echo \"rc=$?\"\nrc=0"
    );
}

/// Without a label the kinds of line decide, or how many there can be, or that the
/// numbers in front begin again.
#[test]
fn two_commands_are_told_apart_by_what_each_can_print() {
    for (script, printed) in [
        (
            "grep -n fn a.rs | head -2; git status --short",
            "3:fn a\n9:fn b\n M a.rs",
        ),
        ("head -2 a; tail -1 b", "one\ntwo\nthree"),
        ("grep -n fn a.rs; grep -n fn b.rs", "3:fn a\n9:fn b\n4:fn c"),
        ("sed -n '3,4p' a; sed -n '9p' b", "one\ntwo\nthree"),
        ("ls -l src; date", "total 4\n-rw-r--r-- 1 me 9 a\nToday"),
    ] {
        let (first, second) = script.split_once("; ").expect("two");
        let lines: Vec<&str> = printed.lines().collect();
        let (last, before) = lines.split_last().expect("lines");
        assert_eq!(
            drawn(script, printed),
            format!("$ {first}\n{}\n$ {second}\n{last}", before.join("\n"))
        );
    }
}

/// What each program can have printed, and what it cannot: then nothing is told apart.
#[test]
fn a_program_is_known_by_the_lines_it_prints() {
    let eleven = ["x"; 11].join("\n");
    for (command, can, cannot) in [
        ("head -2 f", "a\nb", Some("a\nb\nc")),
        ("head -n 2 f", "a\nb", Some("a\nb\nc")),
        ("tail f", "a", Some(eleven.as_str())),
        ("tail -n +2 f", &eleven, None),
        ("head -2 f g", "==> f <==\na\nb\n\n==> g <==", None),
        ("cat f | tail -1", "a", Some("a\nb")),
        ("sed -n '2,3p;9p' f", "a\nb\nc", Some("a\nb\nc\nd")),
        ("sed -n '/x/,9p' f", &eleven, None),
        ("wc -l < f", "      12", Some("12 f")),
        ("wc -l f g", "  1 f\n  2 g\n  3 total", Some("f")),
        ("grep -c x f", "3", Some("f:3")),
        ("grep -c x f g", "f:3\ng:0", Some("x")),
        ("grep -n x f", "1:x\n5:ax", Some("5:x\n1:x")),
        ("grep -n x f", "1:x", Some("1:y")),
        ("grep -in x f", "1:X", Some("1:y")),
        ("grep -rn x d", "d/a:7:x\nd/b:1:x", Some("7:y")),
        ("grep -rhn x d", "7:x\n1:x", Some("d/a:7:x")),
        // One file is there of several that were asked for.
        ("grep -n x *.c", "7:x", Some("7:y")),
        // And one may be there twice.
        ("grep -n x a.c *.c", "a.c:7:x\na.c:7:x", None),
        ("grep -c x *.c", "7", Some("x")),
        (
            "grep -n x a b",
            "ugrep: warning: b: No such file or directory\n7:x",
            None,
        ),
        ("ssh h 'ls *.c'", "zsh:1: no matches found: *.c", None),
        ("grep -vn x f", "1:y", Some("y")),
        ("grep -m1 x f", "x", Some("x\nx")),
        ("grep -F 'a.b' f", "xa.b", Some("xaxb")),
        ("grep -n x f | cut -c1-80", "1:x", Some("x")),
        ("grep -n x f | cut -c1-5", "1:x", None),
        ("grep -rn x d | grep -v z | head", "d/a:7:x", Some("x")),
        ("git status -s", " M a\n?? b", Some("    a")),
        (
            "git log --oneline -2",
            "abcdef1 a\nabcdef2 b",
            Some("commit abcdef1"),
        ),
        ("git log --oneline --stat -2", "abcdef1 a\n f | 2 +", None),
        ("git log -1 --format='%h %s'", "abcdef1 a", Some("a")),
        (
            "git log -1 --format='%h %s'",
            "abcdef1 a",
            Some("abcdef1 a\nabcdef2 b"),
        ),
        (
            "git log -2 --pretty=format:%h",
            "abcdef1\nabcdef2",
            Some("abc"),
        ),
        ("git log -1 --format='to %h'", "to abcdef1", Some("abcdef1")),
        ("git log -1 --pretty=tformat:%h", "abcdef1", Some("abc")),
        ("git log -1 --format='%h%n%b'", "abcdef1\na\nb", None),
        ("git log -1 --format=%s", "a", Some("a\nb")),
        ("git log -1 --format=\"$F\"", "a", None),
        (
            "git diff --stat",
            " a.rs | 2 +-\n 1 file changed, 1 insertion(+)",
            Some("a"),
        ),
        ("ls -l", "total 8\n-rw-r--r--  1 me  a", Some("a")),
        ("date", "Thu Dec 24", Some("a\nb")),
        ("mkdir d", "mkdir: d: File exists", Some("a")),
        ("git add f", "fatal: pathspec", None),
        ("python3 -c 'a = 1'", "", None),
    ] {
        let told = |printed: &str| {
            let printed = format!("{printed}\nend");
            let drawn = drawn(
                &format!("{command}; echo end"),
                printed.trim_start_matches('\n'),
            );
            drawn.ends_with("$ echo end\nend")
        };
        assert!(told(can), "{command} can print {can:?}");
        if let Some(cannot) = cannot {
            assert!(!told(cannot), "{command} cannot print {cannot:?}");
        }
    }
}

/// A `head` mostly prints as many lines as it lets through, which makes one place
/// likely and not the only one.
#[test]
fn a_place_that_is_only_likely_says_so() {
    assert_eq!(
        drawn("cat a | head -2; cat b | tail -5", "one\ntwo\nthree\nfour"),
        "$ cat a | head -2\n≈ one\n≈ two\n$ cat b | tail -5\n≈ three\n≈ four"
    );
    // Told to be quiet, `git` says something only when it must.
    assert_eq!(
        drawn("tail -1 a; git push -q 2>&1 | tail -1; ls", "one\ntwo"),
        "$ tail -1 a\n≈ one\n$ git push -q 2>&1 | tail -1\n$ ls\n≈ two"
    );
}

/// A function the script defines prints whatever it says, under a program's name too.
#[test]
fn a_function_is_not_the_program_it_is_named_after() {
    assert_eq!(
        drawn("wc() { cat a; }; wc; echo done", "one\ntwo\ndone"),
        "$ wc\none\ntwo\n$ echo done\ndone"
    );
}

/// The words in front of something that is not known are enough to know a line by.
/// Its value may run on over more lines, so it is only likely.
#[test]
fn a_label_is_gone_by_whatever_comes_after_it() {
    for (label, printed) in [
        ("echo \"at $(git rev-parse HEAD)\"", "at f4b86"),
        ("echo \"at $x\"", "at "),
        ("echo at \"$x\" and on", "at 1 and on"),
    ] {
        assert_eq!(
            drawn(
                &format!("cat a; {label}; cat b"),
                &format!("one\n{printed}\ntwo\nthree")
            ),
            format!("$ cat a\n≈ one\n$ {label}\n≈ {printed}\n$ cat b\n≈ two\n≈ three")
        );
    }
    // The value alone may be anything.
    assert_eq!(
        drawn("echo \"$x\"; cat b", "one\ntwo"),
        "$ echo \"$x\"\n$ cat b\none\ntwo"
    );
}

/// Whatever became of the call, a line that begins as an `echo` does is its own.
#[test]
fn a_command_that_failed_does_not_take_the_label_before_it() {
    let script = "p=$(cat a.pid); echo \"pid=$p\"; ps -p \"$p\" | tail -1";
    let printed = "pid=\nps: Invalid (zero-length) process id";
    assert_eq!(
        drawn_with(&Files::new(), script, printed, Some(false)),
        "$ p=$(cat a.pid)\n$ echo \"pid=$p\"\n≈ pid=\n$ ps -p \"$p\" | tail -1\n≈ ps: Invalid (zero-length) process id"
    );
}

/// `echo` alone ends a line that was left open, and is a blank line only after one
/// that was not.
#[test]
fn an_echo_of_nothing_may_only_end_a_line() {
    assert_eq!(
        drawn(
            "for x in a b; do printf '%s ' $x; f $x; echo; done; date",
            "a 1\nb 2\nFriday"
        ),
        "$ printf '%s ' a\n$ f a\n$ echo\n$ printf '%s ' b\n$ f b\na 1\nb 2\n$ echo\n$ date\nFriday"
    );
    assert_eq!(
        drawn("cat a; echo; head -2 b", "one\n\ntwo\nthree"),
        "$ cat a\n≈ one\n$ echo\n≈ \n$ head -2 b\n≈ two\n≈ three"
    );
}

/// The tool cuts what is blank off the end, and with it the space a label left for a
/// value that is empty.
#[test]
fn a_label_without_its_value_is_still_the_label() {
    let script = "ls; echo \"on: $(pgrep x)\"; echo \"off: $(pgrep y)\"";
    assert_eq!(
        drawn(script, "a\non: \noff:"),
        "$ ls\n≈ a\n$ echo \"on: $(pgrep x)\"\n≈ on: \n$ echo \"off: $(pgrep y)\"\noff:"
    );
}

/// `a && b || c` succeeds without `b`.
#[test]
fn a_command_with_another_to_fall_back_on_may_not_have_run() {
    assert_eq!(
        drawn("ls; pgrep x > /dev/null && echo on || echo off", "a\noff"),
        "$ ls\n≈ a\n$ pgrep x > /dev/null\n$ echo on\n$ echo off\n≈ off"
    );
}

/// What `time` says comes after what it timed, a whole pipeline too.
#[test]
fn a_pipeline_that_is_timed_is_followed_by_its_times() {
    let times = "\nreal\t0m1.0s\nuser\t0m0.5s\nsys\t0m0.1s";
    for (timed, mark) in [("time make", "≈ "), ("time make | tail -1", "")] {
        let marked = times.replace('\n', &format!("\n{mark}"));
        assert_eq!(
            drawn(&format!("{timed}; date"), &format!("done\n{times}\nFriday")),
            format!("$ {timed}\n{mark}done\n$ time\n{mark}{marked}\n$ date\nFriday")
        );
    }
}

/// `nix develop` has its own to say before the commands it opens a shell for.
#[test]
fn what_nix_says_is_not_of_the_command_it_runs() {
    let own = "warning: Git tree '/repo' is dirty\n\
        building '/nix/store/a-nix-shell-env.drv'...";
    let mark = |text: &str| text.replace('\n', "\n≈ ");
    for opened in ["nix develop -c bash", "nix-shell -p jq --run"] {
        let script = match opened.ends_with("bash") {
            true => format!("{opened} -c 'make; date'"),
            false => format!("{opened} 'make; date'"),
        };
        let nix = opened.replace(" -c bash", "").replace(" --run", "");
        assert_eq!(
            drawn(&script, &format!("{own}\none\nFriday")),
            format!("$ {nix}\n≈ {}\n$ make\n≈ one\n$ date\nFriday", mark(own))
        );
    }
    assert_eq!(
        drawn("nix develop -c bash -c 'if then'; echo a", "x\na"),
        "$ nix develop -c bash -c 'if then'\nx\n$ echo a\na"
    );
    assert_eq!(
        drawn(
            "echo a; nix develop -c wc -l < f",
            &format!("a\n{own}\n      12")
        ),
        format!("$ echo a\na\n$ nix develop -c wc -l < f\n{own}\n      12")
    );
}

/// What goes wrong inside `$( )` is said on the terminal, before what it is for.
#[test]
fn a_complaint_from_inside_a_word_is_of_the_command_it_is_a_word_of() {
    assert_eq!(
        drawn(
            "date; echo n=$(cat f); n=$(sort g); ls",
            "Friday\ncat: f: No such file\nn=\nsort: g: No such file\na"
        ),
        "$ date\nFriday\n$ echo n=$(cat f)\ncat: f: No such file\nn=\n$ n=$(sort g)\n≈ sort: g: No such file\n$ ls\n≈ a"
    );
}

/// The name `mktemp` picks is not known, and none is made up for it.
#[test]
fn a_temporary_directory_is_named_as_written() {
    let known = files(&[("/repo/a", "one\n"), ("/repo/b", "two\n")]);
    let script = "T=$(mktemp -d); echo \"in $T\"; cat a; cat b; ls $T/*.c; rm -rf $T";
    let printed = "in /tmp/tmp.x1\none\ntwo\na.c";
    assert_eq!(
        drawn_with(&known, script, printed, Some(true)),
        "$ T=$(mktemp -d)\n$ echo \"in $T\"\nin /tmp/tmp.x1\n$ cat a\none\n$ cat b\ntwo\n$ ls $T/*.c\na.c\n$ rm -rf $T"
    );
}

/// A large `head` is no evidence: it is more often not full than full.
#[test]
fn a_large_count_is_not_taken_to_be_full() {
    let lines = ["x"; 25].join("\n");
    assert_eq!(
        drawn("cat a | head -20; cat b | head -30", &lines),
        format!("$ cat a | head -20\n$ cat b | head -30\n{lines}")
    );
}

/// Nothing says where the one ends and the other begins, so nobody does.
#[test]
fn what_cannot_be_told_apart_stays_together() {
    assert_eq!(
        drawn("cat a; cat b; echo done", "one\ntwo\ndone"),
        "$ cat a\n$ cat b\none\ntwo\n$ echo done\ndone"
    );
    // Nor of what these cannot have printed.
    assert_eq!(drawn("echo a; echo b", "c\nd"), "$ echo a\n$ echo b\nc\nd");
}

/// With the files as they were, the text itself decides — unless one has changed.
#[test]
fn a_file_that_is_known_is_matched_word_for_word() {
    let known = files(&[("/repo/a", "one\ntwo\n"), ("/repo/b", "three\n")]);
    let script = "cat a; cat b; sed -n '2p' a";
    let apart = "$ cat a\none\ntwo\n$ cat b\nthree\n$ sed -n '2p' a\ntwo";
    let draw = |printed| drawn_with(&known, script, printed, Some(true));
    assert_eq!(draw("one\ntwo\nthree\ntwo"), apart);
    assert_eq!(
        draw("one\n2\nthree\n2"),
        "$ cat a\n$ cat b\n≈ one\n≈ 2\n≈ three\n$ sed -n '2p' a\n≈ 2"
    );
}

/// The tool gives a call's output without the blank lines at its ends.
#[test]
fn blank_lines_missing_at_either_end_are_not_missed() {
    assert_eq!(
        drawn("echo; echo a; echo", "a"),
        "$ echo\n$ echo a\na\n$ echo"
    );
    assert_eq!(
        drawn("echo $x; echo a; echo $y", "a"),
        "$ echo $x\n$ echo a\na\n$ echo $y"
    );
    let known = files(&[("/repo/a", "\none\n"), ("/repo/b", "two\nthree\n\n")]);
    assert_eq!(
        drawn_with(&known, "cat a; cat b", "one\ntwo\nthree", Some(true)),
        "$ cat a\none\n$ cat b\ntwo\nthree"
    );
}

/// A command says what is wrong in its own name, and one after it did not say that.
#[test]
fn a_complaint_is_of_the_command_that_makes_it() {
    assert_eq!(
        drawn("rm a; ls -l b; echo ok", "rm: a: No such file\ntotal 0\nok"),
        "$ rm a\nrm: a: No such file\n$ ls -l b\ntotal 0\n$ echo ok\nok"
    );
    // Sent into the pipe, it is one of the lines that come through.
    assert_eq!(
        drawn(
            "grep -n x a 2>&1 | head -1; ls -l b",
            "grep: a: No such file\ntotal 0"
        ),
        "$ grep -n x a 2>&1 | head -1\ngrep: a: No such file\n$ ls -l b\ntotal 0"
    );
}

/// A program in Python that breaks off says so in a traceback, to its last line.
#[test]
fn a_traceback_is_of_the_python_that_broke_off() {
    let one = |error| {
        format!(
            "Traceback (most recent call last):\n  File \"<stdin>\", line 2\n    run()\n{error}: 0"
        )
    };
    let raised = format!(
        "{}\n\nDuring handling of the above exception, another exception occurred:\n\n{}",
        one("KeyError"),
        one("AssertionError")
    );
    let shown = drawn(
        "python3 fix.py; sed -n '1,9p' a.py",
        &format!("{raised}\n    x = 1\n    y = 2"),
    );
    let (python, sed) = shown.split_once("\n$ sed").expect("both");
    assert_eq!(
        python.replace("≈ ", ""),
        format!("$ python3 fix.py\n{raised}")
    );
    assert_eq!(sed, " -n '1,9p' a.py\n≈     x = 1\n≈     y = 2");
}

/// A call that failed stopped somewhere, and what follows may not have run.
#[test]
fn a_call_that_failed_may_have_stopped_anywhere() {
    let script = "cat a && echo built && echo sent";
    let draw = |ok| drawn_with(&Files::new(), script, "x\nbuilt", ok);
    assert_eq!(
        draw(Some(false)),
        "$ cat a\n≈ x\n$ echo built\n≈ built\n$ echo sent"
    );
}

#[test]
fn a_script_run_elsewhere_is_drawn_there() {
    assert_eq!(
        drawn(
            "ssh isis 'uptime; ls -l /srv'; echo here",
            "up 3 days\ntotal 0\nhere"
        ),
        "$ ssh isis\nisis $ uptime\nup 3 days\nisis $ ls -l /srv\ntotal 0\n$ echo here\nhere"
    );
}

/// A time and a load are known by their shape, so a line in between stays where it is.
#[test]
fn a_time_in_a_known_format_is_no_other_line() {
    assert_eq!(
        drawn(
            "cat f | tail -2; date +%T; uptime | sed 's/.*load/load/'; cat g",
            "one\n17:58:53\nload average: 1.0, 2.0, 3.0\ntwo"
        ),
        "$ cat f | tail -2\none\n$ date +%T\n17:58:53\n$ uptime | sed 's/.*load/load/'\nload average: 1.0, 2.0, 3.0\n$ cat g\ntwo"
    );
    assert_eq!(
        drawn("cat f; date '+at %H:%M'", "at 9\nat 09:30"),
        "$ cat f\nat 9\n$ date '+at %H:%M'\nat 09:30"
    );
}

/// What is left running prints at any time, among what the others do, until it is waited
/// for.
#[test]
fn commands_that_run_at_once_are_not_told_apart() {
    assert_eq!(
        drawn(
            "echo a; cat b & grep -c x c & wait; date +%H:%M",
            "a\n3\nb\n09:30"
        ),
        "$ echo a\na\n$ cat b\n$ grep -c x c\n3\nb\n$ wait\n$ date +%H:%M\n09:30"
    );
    // One that prints nothing is no matter.
    assert_eq!(
        drawn("sleep 9 & echo a; echo b", "a\nb"),
        "$ sleep 9\n$ echo a\na\n$ echo b\nb"
    );
}

/// Every reading of a few lines by a few commands, by trying them all: a place is
/// sure exactly where they agree.
#[test]
fn a_place_is_sure_where_every_reading_has_it() {
    /// Commands, and whether each can have printed these lines.
    type Printer = (&'static str, fn(&[&str]) -> bool);
    const PRINTERS: [Printer; 6] = [
        ("echo a", |lines| lines == ["a"]),
        ("cat f", |_| true),
        ("cat f | head -2", |lines| lines.len() <= 2),
        ("grep -n x f", |lines| {
            lines.iter().all(|line| line.ends_with(":x"))
                && lines.windows(2).all(|two| two[0] < two[1])
        }),
        ("rm f", |lines| {
            lines.iter().all(|line| line.starts_with("rm: "))
        }),
        ("wc -l < f", |lines| lines == ["7"]),
    ];
    const LINES: [&str; 5] = ["a", "1:x", "2:x", "7", "rm: f: gone"];
    // Every way to cut `lines` into one piece for each printer.
    fn readings(printers: &[Printer], lines: &[&str], from: usize, out: &mut Vec<Vec<usize>>) {
        let Some(((_, can), rest)) = printers.split_first() else {
            if lines.is_empty() {
                out.push(Vec::new());
            }
            return;
        };
        for end in 0..=lines.len() {
            if can(&lines[..end]) {
                let mut after = Vec::new();
                readings(rest, &lines[end..], from + end, &mut after);
                for mut ends in after {
                    ends.insert(0, from + end);
                    out.push(ends);
                }
            }
        }
    }
    // A fixed walk over the possibilities: the same every run.
    let mut dice = 7usize;
    let mut throw = |sides: usize| {
        dice = dice.wrapping_mul(1_103_515_245).wrapping_add(12_345) % (1 << 31);
        dice / 65_536 % sides
    };
    let (mut checked, mut sure_places) = (0, 0);
    for _ in 0..4_000 {
        let printers: Vec<Printer> = (0..2 + throw(3)).map(|_| PRINTERS[throw(6)]).collect();
        let lines: Vec<&str> = (0..throw(7)).map(|_| LINES[throw(5)]).collect();
        let mut all = Vec::new();
        readings(&printers, &lines, 0, &mut all);
        if all.is_empty() {
            continue;
        }
        let script: Vec<&str> = printers.iter().map(|(script, _)| *script).collect();
        let script = script.join("; ");
        let tree = reader::syntax::parse(&script).expect("parses");
        let acts = acts(&tree, &script, "/repo", HOME, &Files::new());
        assert_eq!(acts.len(), printers.len());
        let blocks = split(&acts, &lines, Some(true));
        checked += 1;
        for (at, block) in blocks.iter().enumerate() {
            let Block {
                acts, lines: ends, ..
            } = block;
            if acts.end == printers.len() {
                continue;
            }
            // Its end is sure where this block is, or the next: `sure` is of both sides.
            let only = all
                .iter()
                .all(|ends| ends[acts.end - 1] == all[0][acts.end - 1]);
            let sure = block.sure && blocks[at + 1].sure;
            if sure || only {
                sure_places += 1;
                assert_eq!(ends.end, all[0][acts.end - 1], "{script}\n{lines:?}");
            }
            assert!(!sure || only, "{script}\n{lines:?}\n{blocks:?}\n{all:?}");
        }
    }
    assert!(
        checked > 500 && sure_places > 500,
        "{checked}, {sure_places}"
    );
}

/// A program or a file's text that stands in the script is kept beside its command.
#[test]
fn a_text_given_in_the_script_is_kept() {
    let script = "cat > a.py <<'E' && python3 a.py\nprint(1)\nE";
    let tree = reader::syntax::parse(script).expect("parses");
    let acts = acts(&tree, script, "/repo", HOME, &Files::new());
    let given: Vec<Option<&str>> = acts.iter().map(|act| act.given.as_deref()).collect();
    assert_eq!(given, [Some("print(1)\n"), None]);
}
