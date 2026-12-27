//! What a command did, in words.

use reader::predict::{Files, acts};
use reader::screen::{Cut, Role};

/// Each command of a script in words: code in backticks, a heading with `#`, what the
/// script says with `“`, a place with `@`, what only serves in brackets.
fn told(script: &str) -> Vec<String> {
    let tree = reader::syntax::parse(script).expect("parses");
    let acts = acts(&tree, script, "/repo", "/home/me", &Files::new());
    let told = acts.into_iter().map(|act| {
        let words = act.phrase.words.iter().map(|piece| match piece.code {
            true => format!("`{}`", piece.text),
            false => piece.text.clone(),
        });
        let words: String = words.collect();
        let cut = match act.phrase.cut {
            Some(Cut::First(count)) => format!(" [first {count}]"),
            Some(Cut::Last(count)) => format!(" [last {count}]"),
            None => String::new(),
        };
        let words = match act.host {
            Some(host) => format!("{host}: {words}"),
            None => words,
        };
        match act.phrase.role {
            Role::Heading => format!("# {}", act.command),
            Role::Says => format!("“ {}", act.command),
            Role::Place => format!("@ {words}"),
            Role::Aside => format!("({})", act.command),
            Role::Asks | Role::Does => format!("{words}{cut}"),
        }
    });
    told.collect()
}

/// What each asks for is said, and what only trims it is not.
#[test]
fn a_command_is_told_by_what_it_asks_for() {
    for (command, words) in [
        ("cat src/a.rs", "Read `a.rs`"),
        ("cat a.rs b.rs c.rs d.rs", "Read `a.rs`, `b.rs` and 2 more"),
        ("cat a/x.rs b/x.rs", "Read `a/x.rs` and `b/x.rs`"),
        ("cat a.rs | head -20 | cut -c1-80", "Read `a.rs` [first 20]"),
        ("tail -5 log", "Read `log` [last 5]"),
        ("tail -n +5 log", "Read `log`, from line 5"),
        ("head -c 300 log", "Read `log`, its start"),
        ("sed -n '3,9p' a.rs", "Read `a.rs`, lines 3–9"),
        (
            "sed -n '1,9p;20p;30,$p' a.rs",
            "Read `a.rs`, lines 1–9, 20, 30 on",
        ),
        (
            "sed -n '/fn a/,/^}/p' a.rs",
            "Read `a.rs`, from `fn a` to `^}`",
        ),
        (
            "sed -n '3,9p' a.rs | head -2",
            "Read `a.rs`, lines 3–9 [first 2]",
        ),
        ("grep -n x a.rs", "Search `a.rs` for `x`"),
        ("cat a.rs | grep x", "Search `a.rs` for `x`"),
        ("grep x a.rs /dev/null", "Search `a.rs` for `x`"),
        ("sed 's/a/b/' a.rs", "Read `a.rs`, `s/a/b/`"),
        (
            r"grep -n 'fn a\|fn b' a.rs",
            "Search `a.rs` for `fn a` or `fn b`",
        ),
        ("grep -E 'a|b|c|d' f", "Search `f` for `a`, `b` or 2 more"),
        ("grep -F 'a|b' f", "Search `f` for `a|b`"),
        (
            r"grep -rn '\bx\.y\b' src --include=*.rs",
            "Search `src` (`*.rs`) for `x.y`",
        ),
        (
            "grep -rn x src | grep -v test",
            "Search `src` for `x`, without `test`",
        ),
        ("grep -v x f", "Read `f`, without `x`"),
        ("grep -rl x src", "Find the files with `x` in `src`"),
        ("grep -rn x", "Search this folder for `x`"),
        ("grep -c x f", "Count the lines with `x` in `f`"),
        ("grep x f | wc -l", "Count the lines with `x` in `f`"),
        (
            "grep -rn x src --exclude-dir=gen",
            "Search `src` for `x`, without `gen`",
        ),
        ("ls", "List this folder"),
        (
            "ls -lat log | head -3",
            "List `log`, newest first [first 3]",
        ),
        ("ls a/*.rs | wc -l", "Count the files in `a/*.rs`"),
        ("wc -l < f", "Count the lines of `f`"),
        ("cat f | sort | uniq -c", "Count each line of `f`"),
        (
            "grep -o x f | sort | uniq -c",
            "Count each line with `x` in `f`",
        ),
        (
            "find src -name '*.rs' -mmin -30",
            "Find `*.rs` changed in the last 30 minutes in `src`",
        ),
        ("diff a/x b/x", "Compare `a/x` with `b/x`"),
        ("jq '.a | .b' f.json", "Read `f.json`, `.a | .b`"),
        ("git status --short", "Show what is not committed"),
        (
            "git -C ../b status -s | wc -l",
            "Count what is not committed in `b`",
        ),
        ("git log --oneline -1", "Show the last commit"),
        (
            "git log -3 --format=%h -- a.rs",
            "Show the last 3 commits of `a.rs`",
        ),
        (
            "git log origin/main..HEAD",
            "Show the commits in `origin/main..HEAD`",
        ),
        (
            "git log -1 --format=%B | grep -c x",
            "Count the lines with `x` in the last commit",
        ),
        ("git diff --stat", "Show how much changed"),
        (
            "git diff HEAD~1 -- a.rs",
            "Show what changed since `HEAD~1` in `a.rs`",
        ),
        (
            "git diff --cached --name-only",
            "Show which files are staged",
        ),
        ("git show HEAD:src/a.rs", "Read `a.rs` as of `HEAD`"),
        ("git show --stat abcdef1", "Show how much `abcdef1` changed"),
        ("git grep -n x -- src", "Search `src` for `x`"),
        ("git ls-files | grep x", "Show the tracked files with `x`"),
        ("adb devices | wc -l", "Count the phones"),
        (r"grep -E '\b(a|b)\.c' f", r"Search `f` for `\b(a|b)\.c`"),
        (
            r"grep -E '^\[x\]|[0-9|]+\.|(a|b)' f",
            r"Search `f` for `^[x]`, `[0-9|]+\.` or `(a|b)`",
        ),
        (
            "ps aux | grep cargo | grep -v grep",
            "Show the processes with `cargo`, without `grep`",
        ),
        ("curl -s https://a.org/b", "Get `a.org/b`"),
        (
            "curl -s 'https://api.example.org/v1/things/search?q=a%20long%20question&size=20'",
            "Get `search?q=a%20long%20question&size=20` from api.example.org",
        ),
        (
            "curl -s https://a.org/b | python3 -c 'x'",
            "Get `a.org/b`, through a Python program",
        ),
        ("task show 12 | head -5", "Read task #12 [first 5]"),
        ("which jq rg", "Show where `jq` and `rg` are"),
        ("git diff | grep '^+'", "Show what changed, lines with `^+`"),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
}

/// What it does is said with all that matters about it.
#[test]
fn a_command_that_does_something_is_told_by_what_it_does() {
    for (command, words) in [
        ("git push -q origin main", "Push"),
        ("git push --force-with-lease", "Force-push"),
        (
            "git commit -q -m 'a: b\n\nc' -- x.rs",
            "Commit `x.rs`, “a: b”",
        ),
        ("git commit --amend --no-edit", "Add to the last commit"),
        ("git push 2>&1 | grep -v remote | tail -1", "Push [last 1]"),
        (
            "git commit --no-verify -m a",
            "Commit “a”, without its checks",
        ),
        ("git -C ../b fetch -q", "Fetch in `b`"),
        ("cp a/x.rs b/x.rs", "Copy `a/x.rs` to `b/x.rs`"),
        (
            "rsync -a --delete a/ b",
            "Copy `a` to `b`, removing what else is there",
        ),
        ("scp -q x.py me@horus.vpn:dev/x.py", "Copy `x.py` to horus"),
        ("rm -rf target", "Remove `target`"),
        ("sleep 20", "Wait 20 s"),
        ("sed -i '' 's/a/b/' src/x.rs", "Change `x.rs`, `s/a/b/`"),
        ("sed -i.bak -e 's/a/b/' x.rs", "Change `x.rs`, `s/a/b/`"),
        (
            "adb -s 10.0.0.9:5555 install -r a.apk",
            "Install `a.apk` on 10.0.0.9",
        ),
        (
            "adb exec-out screencap -p > a.png",
            "the phone: Photograph the screen, into `a.png`",
        ),
        ("cat > a/x.sh <<'E'\nls\nE", "Write `x.sh`"),
        ("echo a >> log", "Add to `log`"),
        ("make > build.log 2>&1", "Run `make`, into `build.log`"),
        (
            "python3 - <<'E'\nopen('a.rs', 'w').write('x')\nE",
            "Write `a.rs`",
        ),
        (
            "python3 - <<'E'\ns = open('a.rs').read()\nopen('a.rs', 'w').write(s + 'x')\nE",
            "Change `a.rs`",
        ),
        (
            "python3 - <<'E'\nopen('a.rs', 'w').write('x')\nopen(some(), 'w').write('x')\nE",
            "Run a Python program that writes `a.rs`",
        ),
        ("python3 - <<'E'\nprint(1)\nE", "Run a Python program"),
        (
            "python3 - <<'E'\nprint(open('a.json').read())\nE",
            "Run a Python program over `a.json`",
        ),
        (
            "python3 -c \"import sqlite3; sqlite3.connect('a.db')\" | grep x",
            "Run a Python program over `a.db`, lines with `x`",
        ),
        ("perl -pi -e 's/a/b/' x.rs", "Change `x.rs`, `s/a/b/`"),
        (
            "bash scripts/build.sh 60 2>&1 | tail -3",
            "Run `build.sh 60` [last 3]",
        ),
        (
            "timeout 60 cargo clippy -p a | grep ok",
            "Run `cargo clippy -p a`, lines with `ok`",
        ),
        (
            "nix develop --command cargo test -p a | grep ok",
            "Run the tests of `a`",
        ),
        ("command -v jq", "Show where `jq` is"),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
}

/// A loop is told by what it is for.
#[test]
fn a_loop_is_told_by_what_it_waits_for_or_does_with_each() {
    for (command, words) in [
        (
            "until grep -q done log; do sleep 5; done",
            "Wait until `log` has `done`",
        ),
        (
            "until [ -s a/x.json ] && grep -q y a/log; do sleep 5; done",
            "Wait until `x.json` is not empty and `log` has `y`",
        ),
        (
            "until gh run view 7 | grep -q completed; do sleep 5; done",
            "Wait until `gh run view 7` has `completed`",
        ),
        (
            "while pgrep -f build.sh > /dev/null; do sleep 5; done",
            "Wait while a process of `build.sh` runs",
        ),
        (
            "until ! kill -0 71 2> /dev/null; do sleep 5; done",
            "Wait while process `71` runs",
        ),
        (
            "for i in $(seq 1 9); do [ -f x ] && break; sleep 5; done",
            "Wait until `x` is there, at most 9 times",
        ),
        (
            "for i in $(seq 1 9); do sleep 5; grep -q y log && break; done",
            "Wait until `log` has `y`, at most 9 times",
        ),
        (
            "until ssh isis 'test -s a/x.out' || [ $n -ge 9 ]; do sleep 5; n=$((n+1)); done",
            "Wait until `x.out` is not empty on isis, or give up",
        ),
        (
            "for f in $(git ls-files); do echo \"== $f\"; cat $f | head -3; done",
            "For each `$f` of `$(git ls-files)`: read `$f`",
        ),
        (
            "for f in src/*.rs; do grep -c x $f; cp $f b/; done | sort",
            "For each `$f` of `src/*.rs`: count the lines with `x` in `$f`, then copy `$f` to `b`",
        ),
        (
            "for f in a/x.rs b.rs c.rs d.rs; do cat $f; done | wc -l",
            "For each `$f` of `x.rs`, `b.rs` and 2 more: read `$f`, only how many lines",
        ),
        (
            "for f in $(git ls-files); do echo $f; done",
            "Show each of `$(git ls-files)`",
        ),
        (
            "for f in a/*.log; do echo \"$f: $(tail -1 $f)\"; done",
            "For each `$f` of `a/*.log`: say `$f: $(tail -1 $f)`",
        ),
        (
            "for f in *.rs; do diff $f b/$f; done > a/b.patch",
            "For each `$f` of `*.rs`: compare `$f` with `b/$f`, into `b.patch`",
        ),
        (
            "until [ ! -e a/index.lock ] && ! pgrep -f gate > /dev/null; do sleep 5; done",
            "Wait until `index.lock` is not there and no process of `gate` runs",
        ),
        (
            "until make -q; do sleep 5; done",
            "Wait until `make -q` works",
        ),
        (
            "for i in $(seq 9); do s=$(a b); if [ \"$s\" = up ]; then echo $i; break; fi; sleep 5; done",
            "Wait until `$s` is `up`, at most 9 times",
        ),
        (
            "while read -r f b; do cp $f x; done < a/list.txt",
            "For each line `$f` of `list.txt`: copy `$f` to `x`",
        ),
        (
            "git ls-files | head -3 | while read f; do wc -l $f; done | sort",
            "For each line `$f` of `git ls-files | head -3`: count the lines of `$f`",
        ),
        (
            "for r in *; do cd $r || continue; git status -s; done",
            "For each `$r` of `*`: in $r: show what is not committed",
        ),
        (
            "until ssh isis 'test -s a && grep -q x b'; do sleep 5; done",
            "Wait until `a` is not empty and `b` has `x` on isis",
        ),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
}

/// What runs only where a check passes, or fails, is told with it, and nothing after it is.
#[test]
fn a_command_that_a_check_lets_run_is_told_with_the_check() {
    for (command, words) in [
        (
            "for f in *.rs; do grep -q x $f && cp $f b; done",
            "For each `$f` of `*.rs`: if `$f` has `x`, copy `$f` to `b`",
        ),
        (
            "for f in *.rs; do ! grep -q x $f && echo \"no $f\"; done",
            "For each `$f` of `*.rs`: if `$f` has no `x`, say `no $f`",
        ),
        (
            "for f in *; do [ -s $f ] && echo \"ok $f\" || printf '%-9s gone\\n' \"$f\"; done",
            "For each `$f` of `*`: if `$f` is not empty, say `ok $f`, or else say `$f gone`",
        ),
        (
            "for f in *; do ssh isis \"test -f $f\" && [ -s $f ] && cp $f b; done",
            "For each `$f` of `*`: if `$f` is there on isis and `$f` is not empty, copy `$f` to `b`",
        ),
        (
            "for r in */; do [ -d $r/.git ] || continue; echo \"== $r\"; git -C $r fetch; done",
            "For each `$r` of `*`: if `.git` is there, say `== $r`, then fetch in `$r`",
        ),
        (
            "for i in 1 2; do if git push -q; then echo \"at $i\"; exit 0; fi; sleep 9; make; done",
            "For each `$i` of `1` and `2`: if `git push -q` works, say `at $i`, then stop; then wait 9 s, then run `make`",
        ),
        (
            "(if [ $n -gt 3 ]; then make; else echo few; fi) | cat",
            "If `$n` is over 3, run `make`, or else say `few`",
        ),
        (
            "(cd a && [ -f x ] && mv x y && make; cd ../b; ls) | tail -3",
            "In a: if `x` is there, move `x` to `y`, then run `make`; then in ../b: list this folder [last 3]",
        ),
        (
            "{ make || make clean; make b || echo no; } | cat",
            "Run `make`, or else run `make clean`, then run `make b`",
        ),
        (
            "{ until [ -s a ]; do sleep 1; done; cat a; } | cat",
            "Wait until `a` is not empty. Then read `a`",
        ),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
    // Where the rest of these run, and on which of two checks, is not told apart.
    for unsure in [
        "for f in *; do [ -d $f ] && cd $f; ls; done",
        "for f in *; do [ -f $f ] || [ -d $f ] && cat $f; done",
        "for f in *; do make $f & done",
    ] {
        assert_eq!(told(unsure), [format!("Run `{unsure}`")]);
    }
}

/// What models write again and again, by what it is for.
#[test]
fn a_common_way_to_write_a_thing_is_told_as_that_thing() {
    for (command, words) in [
        (
            "sed -n \"$(grep -n 'fn a' src/x.rs | head -1 | cut -d: -f1),+20p\" src/x.rs",
            "Read `x.rs`, from `fn a`, 20 lines on",
        ),
        (
            "find src -name '*.ts' | xargs grep -l 'a b'",
            "Find the files with `a b` among `*.ts` in `src`",
        ),
        (
            "git ls-files | grep rs | xargs grep -h x | wc -l",
            "Count the lines with `x` in the tracked files with `rs`",
        ),
        (
            "scripts/dev bash -c 'cd a && make; cd ../b && make c'",
            "Through `dev`: in a: run `make`, then in ../b: run `make c`",
        ),
        (
            "diff <(sort a) b/c",
            "Compare what `sort a` prints with `c`",
        ),
        (
            "cargo test --release -p a --test b -- c::d --nocapture > log 2>&1",
            "Run the tests of `a` in b, only `c::d`, into `log`",
        ),
        (
            "./gradlew -q --project-dir x/android :core:test --tests '*A*'",
            "Run `:core:test` in android, only `*A*`",
        ),
        ("git checkout -- a/x.rs", "Put back `x.rs` as committed"),
        ("git restore --staged a/x.rs", "Unstage `x.rs`"),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
}

/// A wait is told the same however it is spelled.
#[test]
fn every_spelling_of_a_wait_is_one() {
    for (words, spellings) in [
        (
            "Wait until `log` has `done`, at most 60 times",
            &[
                "for i in $(seq 1 60); do grep -q done log && break; sleep 5; done",
                "for i in $(seq 1 60); do if grep -q done log; then break; fi; sleep 5; done",
                "for n in $(seq 60); do grep -q done log && break; /bin/sleep 5; done",
                "for i in {1..60}; do ! grep -q done log || break; command sleep 5; done",
            ][..],
        ),
        (
            "Wait while process `42` runs, at most 30 times",
            &[
                "for i in $(seq 1 30); do ! kill -0 42 && break; sleep 5; done",
                "for i in $(seq 1 30); do if ! kill -0 42; then break; fi; sleep 5; done",
                "for i in $(seq 1 30); do kill -0 42 2>/dev/null || break; sleep 5; done",
            ],
        ),
    ] {
        for spelling in spellings {
            assert_eq!(told(spelling), [words], "{spelling}");
        }
    }
}

/// A loop that acts, uses its counter or steps through its input is no wait.
#[test]
fn a_loop_that_does_more_is_no_wait() {
    for command in [
        "until grep -q done log; do make; sleep 5; done",
        "until grep -q done log; do ./sleep 5; done",
        "until test -f x; do :; done",
        "while read -r line; do sleep 1; done < list.txt",
        "for i in $(seq 1 60); do grep -q \"$i\" log && break; sleep 5; done",
        "for i in $(seq 1 60); do grep -q x log; sleep 5; done",
        "for i in $(seq 2 60); do grep -q x log && break; sleep 5; done",
        "for i in $(seq 1 30); do test -f a && test -f b || break; sleep 5; done",
    ] {
        let words = told(command);
        assert!(
            words.iter().all(|it| !it.starts_with("Wait")),
            "{command}: {words:?}"
        );
    }
}

/// A group is told by what is in it.
#[test]
fn a_group_is_told_by_what_is_in_it() {
    for (command, words) in [
        ("(time make) 2>&1 | tail -3", "Run `make` [last 3]"),
        (
            "(cd a && git status -s) > b",
            "In a: show what is not committed, into `b`",
        ),
        (
            "{ echo '== a'; cat a; date; } | head -20",
            "Read `a`, then show the time [first 20]",
        ),
        ("{ echo a; echo b; } > c", "Write `c`"),
        (
            "ssh isis 'cd /srv; for f in *.log; do echo \"== $f\"; tail -1 $f; done' | cut -c1-80",
            "isis: In /srv: for each `$f` of `*.log`: read `$f`",
        ),
        (
            "{ ssh isis uptime; ssh amun date; } | cat",
            "Show the load on isis, then show the time on amun",
        ),
        (
            "(make && make test) | tail -3",
            "Run `make`, then run `make test` [last 3]",
        ),
        (
            "nix develop -c bash -c 'cd a && make 2>&1; b; c; d' | grep -c x",
            "In a: run `make`, then run `b`, then 2 more, only how many lines with `x`",
        ),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
}

/// A script that a call writes and runs is told as a program in the command would be.
#[test]
fn a_script_made_to_be_run_is_told_by_what_it_does() {
    let edit = "s = open('a.rs').read()\nopen('a.rs', 'w').write(s + 'x')";
    let script = format!("cat > /tmp/e.py <<'E'\n{edit}\nE\ncd src; python3 /tmp/e.py && make");
    assert_eq!(
        told(&script),
        [
            "(cat > /tmp/e.py <<'E')",
            "@ in /repo/src",
            "Change `a.rs`",
            "Run `make`"
        ]
    );
    assert_eq!(
        told("echo 'print(1)' > e.py; python3 e.py 3; echo x > f.py; python3 g.py"),
        [
            "(echo 'print(1)' > e.py)",
            "Run `e.py 3`",
            "Write `f.py`",
            "Run `g.py`"
        ]
    );
}

/// A name that a loop binds is not what it was before.
#[test]
fn a_loop_is_not_told_by_what_a_name_was() {
    let script = "f=a.rs; cat $f; for f in *.rs; do cat $f; done";
    assert_eq!(
        told(script),
        [
            "(f=a.rs)",
            "Read `a.rs`",
            "For each `$f` of `*.rs`: read `$f`"
        ]
    );
}

/// What the phrase book says, each sentence with the command's own words in it.
#[test]
fn what_is_done_to_a_machine_a_phone_or_a_service_is_told_in_a_sentence() {
    for (command, words) in [
        ("systemctl restart a.service", "Restart `a.service`"),
        ("sudo -n systemctl start a", "Start `a`, as root"),
        ("systemctl is-active a b", "Show which of `a` and `b` run"),
        ("systemctl daemon-reload", "Reload the units"),
        (
            "launchctl kickstart -k gui/$(id -u)/org.example.sync",
            "Restart `sync`",
        ),
        ("launchctl list | grep x", "Show the jobs with `x`"),
        ("kubectl -n a rollout restart deploy/a", "Restart `a`"),
        (
            "kubectl -n a rollout restart deploy/b deploy/c",
            "Restart `b` and `c` in a",
        ),
        (
            "kubectl -n a delete job x --ignore-not-found",
            "Remove the job `x` in a",
        ),
        (
            "kubectl -n a scale deploy b --replicas=0",
            "Scale `b` in a to `0`",
        ),
        (
            "kubectl -n a create job --from=cronjob/b b-now",
            "Start `b` as the job `b-now` in a",
        ),
        (
            "kubectl apply -f k8s/a.yaml -f b.yaml",
            "Apply `a.yaml` and `b.yaml`",
        ),
        ("kubectl get pods -n a | wc -l", "Count the pods in a"),
        (
            "kubectl -n a get deploy/b -o jsonpath='{.status}'",
            "Show `b` in a, `{.status}`",
        ),
        (
            "helm upgrade a b/a --version 1.2 -n c -f v.yaml",
            "Upgrade `a` to `1.2` in c",
        ),
        ("tofu apply -no-color x/dns.plan", "Apply `dns.plan`"),
        (
            "gh run rerun 7 --failed -R me/a",
            "Rerun the CI run `7` in a",
        ),
        ("gh pr merge 3 --squash", "Merge pull request #3"),
        (
            "task add --priority P2 'a: b' --body -",
            "File a task: “a: b”",
        ),
        ("task edit 7 --append x", "Edit task #7"),
        ("task show 7 | grep x", "Search task #7 for `x`"),
        ("adb devices | wc -l", "Count the phones"),
        (
            "fastboot flash boot_a out/boot.img",
            "Flash `boot.img` to `boot_a`",
        ),
        (
            "git push -q origin --delete wip/a",
            "Remove the branch `wip/a` on origin",
        ),
        ("git push origin HEAD:refs/heads/wip/a", "Push `wip/a`"),
        ("git push origin abcdef1:main", "Push"),
        (
            "git push origin --delete main",
            "Remove the branch `main` on origin",
        ),
        ("git push --no-verify", "Push, without its checks"),
        ("docker compose down -v", "Run `docker compose down -v`"),
        (
            "systemctl disable --now a",
            "Run `systemctl disable --now a`",
        ),
        (
            "gh repo create me/a --public --push",
            "Make the public repository `a`",
        ),
        (
            "tofu apply -target=dns.a",
            "Apply the infrastructure's settings for `dns.a`",
        ),
        (
            "kubectl -n a delete job -l b=c",
            "Remove the job with `b=c` in a",
        ),
        (
            "kubectl annotate ingress a x.io/b=c --overwrite",
            "Annotate the ingress `a`",
        ),
        ("kill -9 71", "Stop a process, `71`"),
        ("kill -0 71", "Show whether process `71` runs"),
        ("kill -USR2 71", "Signal a process with `USR2`, `71`"),
        ("pkill -f serve.mjs", "Stop the processes of `serve.mjs`"),
        (
            "curl -s -X POST -H 'a: b' -d '{}' https://a.org/x",
            "Post to `a.org/x`",
        ),
        ("curl -G -d q=1 https://a.org/x", "Get `a.org/x`"),
        (
            "sqlite3 'file:a/x.db?mode=ro' 'SELECT b FROM c'",
            "Read the table `c` in `x.db`",
        ),
        (
            "sqlite3 x.db 'DELETE FROM c'",
            "Delete from the table `c` in `x.db`",
        ),
        ("mariadb -e 'DROP DATABASE a'", "Remove the database `a`"),
        ("bash -n a/x.sh", "Check the syntax of `x.sh`"),
        ("cargo run -q --bin a -- b c", "Run `a b c`"),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
    assert_eq!(
        told("adb -s 10.0.0.9:5555 shell 'input keyevent 26; input tap 1 2; am start -n a.b/.C'"),
        [
            "(ssh 10.0.0.9)",
            "10.0.0.9: Press `POWER`",
            "10.0.0.9: Tap the screen",
            "10.0.0.9: Open `a.b`"
        ]
    );
}

/// A run that changes nothing is no act, and one that only names its program by the end of
/// its path is told as that program.
#[test]
fn what_would_be_done_is_told_apart_from_what_is() {
    for (command, words) in [
        (
            "plan-run deploy --app a --settings s.json",
            "Show what a deploy of `a` would do",
        ),
        ("plan-run deploy --app a --apply", "Deploy `a`"),
        (
            "kubectl apply --dry-run=server -f a.yaml",
            "Show what `kubectl apply -f a.yaml` would do",
        ),
        ("./sync.sh --dry-run", "Show what `sync.sh` would do"),
        ("task done -h", "Run `task done -h`"),
    ] {
        assert_eq!(told(command), [words], "{command}");
    }
    assert_eq!(
        told("exe=$(nix build .#p --print-out-paths)/bin/plan-run && $exe deploy --app a --apply"),
        [
            "(exe=$(nix build .#p --print-out-paths)/bin/plan-run)",
            "Deploy `a`"
        ]
    );
}

/// One option that is not known, and it is the command itself.
#[test]
fn a_command_used_in_a_way_not_known_stands_for_itself() {
    for command in [
        "cat -A f",
        "grep --weird x f",
        "sed -e 's/a/b/' -e 's/c/d/' f",
        "ls -R src",
        "tail -f log",
        "find . -empty",
        "find . -name a -path b",
        "git log --walk-reflogs",
        "git diff --ignore-all-space",
        "git stash",
        "curl --weird a.org",
        "kubectl get pods --weird",
        "date -d yesterday",
        "jq --arg a b .a f",
        "rsync -n a b",
        "task show 1 2",
        "cat f | xargs rm",
        "cat $(find . -name x)",
        "git checkout a",
    ] {
        assert_eq!(told(command), [format!("Run `{command}`")], "{command}");
    }
}

/// What only serves the others is no step, and an `echo` is there for its own words.
#[test]
fn what_is_no_step_of_its_own_is_told_apart() {
    assert_eq!(
        told(
            "make && echo done; [ -f a ] || echo none; cd src || exit 1; x=1; [ -f a ] && cat a; echo '== b'; echo \"rc=$?\"; echo \"$y\""
        ),
        [
            "Run `make`",
            "“ echo done",
            "([ -f a ])",
            "“ echo none",
            "@ in /repo/src",
            "(exit 1)",
            "(x=1)",
            "([ -f a ])",
            "Read `a`",
            "# echo '== b'",
            "“ echo \"rc=$?\"",
            "Show `$y`"
        ]
    );
}

/// What runs on another machine is told as if it were run there.
#[test]
fn a_script_run_elsewhere_is_told_there() {
    assert_eq!(
        told("ssh root@isis.xinutec.org 'uptime; ls /etc'"),
        ["(ssh isis)", "isis: Show the load", "isis: List `etc`"]
    );
    assert_eq!(
        told("H='ssh -p 22 horus'; $H 'cat f | head -2'"),
        [
            "(H='ssh -p 22 horus')",
            "(ssh horus)",
            "horus: Read `f` [first 2]"
        ]
    );
    assert_eq!(
        told("adb -s 10.0.0.9:5555 shell 'getprop a; ls'"),
        [
            "(ssh 10.0.0.9)",
            "10.0.0.9: Show `a`",
            "10.0.0.9: List this folder"
        ]
    );
    assert_eq!(
        told("adb shell ls /sdcard | wc -l"),
        ["the phone: Count the files in `sdcard`"]
    );
}
