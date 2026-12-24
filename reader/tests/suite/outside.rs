//! What a call did that no file here shows, and that a look is not among it.

use reader::outside::{commit, of, of_tool};

fn done(command: &str) -> Vec<String> {
    let ran = reader::project::read(command).expect("reads");
    reader::shell_files::trace(&ran, Some("/home/example/Code/r"), "/home/example")
        .steps
        .iter()
        .flat_map(of)
        .map(|act| match act.on {
            Some(on) => format!("{} · {on}", act.did),
            None => act.did,
        })
        .collect()
}

#[test]
fn what_changes_something_elsewhere_is_said_in_the_commands_own_words() {
    assert_eq!(
        done("git add a && git commit -q -m x && git push -q origin main"),
        ["pushed"]
    );
    assert_eq!(
        done("ssh root@isis.example.org 'kubectl -n health rollout restart deployment/health'"),
        ["kubectl rollout restart · deployment/health"]
    );
    assert_eq!(
        done("adb -s 10.0.0.2:5555 shell am start -n org.example/.Main"),
        ["adb shell am start · org.example/.Main"]
    );
    assert_eq!(done("adb shell 'input tap 540 960'"), ["adb shell input"]);
    assert_eq!(done("task done 2179; task show 2002"), ["task done · 2179"]);
    assert_eq!(
        done("task add --priority P2 'the list: open on groups' --body x"),
        ["task add · the list: open on groups"]
    );
    assert_eq!(
        done("kubectl -n x patch secret pull --type merge -p '{}'"),
        ["kubectl patch · secret pull"]
    );
    assert_eq!(
        done("launchctl kickstart -k gui/$(id -u)/org.example.console"),
        ["launchctl kickstart · gui/$(id -u)/org.example.console"]
    );
    assert_eq!(
        done("./scripts/console-upgrade.sh"),
        ["ran console-upgrade.sh"]
    );
    assert_eq!(
        done("plan-run android-pixel9 --settings s.json --apply"),
        ["ran plan-run · android-pixel9"]
    );
    assert_eq!(
        done("nix develop -c pnpm run publish:console"),
        ["pnpm run publish:console"]
    );
    assert_eq!(done("kill 123"), ["stopped a process"]);
    assert_eq!(
        done("scp a.txt root@isis.example.org:/etc/b.txt"),
        ["copied to isis · /etc/b.txt"]
    );
    assert_eq!(
        done("curl -s -d '{}' 'http://127.0.0.1:8095/api/x?a=1'"),
        ["POST · 127.0.0.1:8095/api/x"]
    );
}

#[test]
fn a_file_or_a_table_changed_elsewhere_is_named() {
    assert_eq!(
        done("ssh isis 'echo a > /etc/b; echo c > /tmp/d; cat /etc/e'"),
        ["changed files on isis · /etc/b"]
    );
    assert_eq!(
        done("ssh isis \"mariadb health -e 'DELETE FROM foo'\""),
        ["changed a database · foo"]
    );
}

/// A harmless look over `ssh` was once drawn as something done to the machine.
#[test]
fn a_look_is_not_an_act_wherever_it_ran() {
    for look in [
        "ssh root@isis 'kubectl get pods; systemctl status k3s; cat /etc/hosts'",
        "kubectl rollout status deployment/x",
        "adb shell dumpsys window | grep mCurrentFocus",
        "adb exec-out screencap -p > /tmp/a.png",
        "gh run list; gh run watch 12",
        "launchctl list | grep nix",
        "plan-run android-pixel9 --settings s.json",
        "curl -s https://example.org/a",
        "curl -G -d q=1 https://example.org/a",
        "kill -0 123",
        "scp root@isis:/etc/b.txt .",
        "ssh isis \"mariadb health -e 'SELECT a FROM foo'\"",
        "./scripts/sync-check.sh; pnpm install; cargo install --list",
        "git log origin/main..; git push --help > /dev/null; echo git push",
        "task list; task show 12",
        "adb shell rm /sdcard/ui.xml; scp a.txt isis:/tmp/a.txt",
        "nix eval --raw .#x --apply 'x: x.y'",
    ] {
        assert_eq!(done(look), [""; 0], "{look}");
    }
}

#[test]
fn a_commit_says_where_and_under_what_words() {
    let made = |command: &str| {
        let ran = reader::project::read(command).expect("reads");
        let steps =
            reader::shell_files::trace(&ran, Some("/home/example/Code"), "/home/example").steps;
        steps
            .iter()
            .filter_map(|step| commit(step, "/home/example"))
            .map(|commit| (commit.dir.unwrap_or_default(), commit.subject))
            .collect::<Vec<_>>()
    };
    let words = Some("a: b".to_string());
    assert_eq!(
        made(
            "cd r && git add x && git commit -q -m 'a: b\n\nmore' -- x > /tmp/c.log 2>&1; git log -1"
        ),
        [("/home/example/Code/r".to_string(), words.clone())]
    );
    assert_eq!(
        made("git -C ~/Code/x commit -qm 'a: b'"),
        [("/home/example/Code/x".to_string(), words)]
    );
    assert_eq!(
        made("cd r; git commit -F -"),
        [("/home/example/Code/r".to_string(), None)]
    );
    assert_eq!(
        made("git commit -m \"$(cat m.txt)\""),
        [("/home/example/Code".to_string(), None)]
    );
    assert_eq!(
        made("ssh isis 'git commit -m a'; git log --grep commit; git show commit"),
        []
    );
}

#[test]
fn a_connector_is_an_act_unless_it_only_looked() {
    let did = |name: &str| of_tool(name).map(|act| act.did);
    assert_eq!(
        did("mcp__claude_ai_Gmail__create_draft").as_deref(),
        Some("Gmail: create draft")
    );
    assert_eq!(did("mcp__claude_ai_Gmail__get_thread"), None);
    assert_eq!(did("SendMessage").as_deref(), Some("sent a message"));
    assert_eq!(did("Read"), None);
}
