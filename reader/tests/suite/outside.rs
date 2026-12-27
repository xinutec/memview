//! What a call did that no file here shows, and that a look is not among it.

use reader::outside::{commit, of, of_tool};

/// Each act as it is said, with the machine it was done on in brackets.
fn done(command: &str) -> Vec<String> {
    let ran = reader::project::read(command).expect("reads");
    let steps =
        reader::shell_files::trace(&ran, Some("/home/example/Code/r"), "/home/example").steps;
    let said = steps.iter().flat_map(of).map(|act| {
        let host = act.host.map(|host| format!("[{host}]"));
        let words = [Some(act.did), act.on, host];
        words.into_iter().flatten().collect::<Vec<_>>().join(" · ")
    });
    said.collect()
}

#[test]
fn what_changes_something_elsewhere_is_said_as_done() {
    for (command, said) in [
        (
            "git add a && git commit -q -m x && git push -q origin main",
            "Pushed",
        ),
        ("git push -f origin wip/a", "Force-pushed · wip/a"),
        (
            "git push origin :wip/a",
            "Removed the branch · wip/a · [origin]",
        ),
        (
            "ssh root@isis.example.org 'kubectl -n a rollout restart deployment/b'",
            "Restarted · b in a · [isis]",
        ),
        (
            "adb -s 10.0.0.2:5555 shell am start -n org.example/.Main",
            "Opened · org.example · [10.0.0.2]",
        ),
        (
            "adb -s $S shell 'input tap 540 960'",
            "Tapped the screen · [the phone]",
        ),
        (
            "adb -s 10.0.0.2:5555 install a/b.apk",
            "Installed · b.apk · [10.0.0.2]",
        ),
        ("task done 2179; task show 2002", "Closed task · #2179"),
        (
            "task add --priority P2 'the list: open on groups' --body x",
            "Filed a task · “the list: open on groups”",
        ),
        (
            "kubectl -n x patch secret pull --type merge -p '{}'",
            "Changed the secret · pull in x",
        ),
        (
            "launchctl kickstart -k gui/$(id -u)/org.example.console",
            "Restarted · console",
        ),
        ("./scripts/upgrade.sh fast", "Ran upgrade.sh · fast"),
        (
            "plan-run a --settings s.json --apply",
            "Applied the plan · a",
        ),
        ("prog a --apply", "Ran prog · a"),
        ("python3 tools/import.py a --apply", "Ran import.py · a"),
        (
            "nix develop -c pnpm run publish:console",
            "Ran publish:console",
        ),
        ("kill 123", "Stopped a process"),
        (
            "scp a.txt root@isis.example.org:/etc/b.txt",
            "Copied · a.txt to b.txt · [isis]",
        ),
        (
            "curl -s -d '{}' 'http://127.0.0.1:8095/api/x?a=1'",
            "Posted to · 127.0.0.1:8095/api/x?a=1",
        ),
        // Said with an option nobody here knows, it is still done.
        (
            "kubectl apply --weird -f a.yaml",
            "Ran kubectl · apply --weird -f a.yaml",
        ),
    ] {
        assert_eq!(done(command), [said], "{command}");
    }
}

#[test]
fn a_file_or_a_table_changed_elsewhere_is_named() {
    assert_eq!(
        done("ssh isis 'echo a > /etc/b; echo c > /tmp/d; cat /etc/e'"),
        ["Changed files · /etc/b · [isis]"]
    );
    assert_eq!(
        done("ssh isis \"mariadb health -e 'DELETE FROM foo'\""),
        ["Deleted from the table · foo · [isis]"]
    );
    assert_eq!(
        done("ssh isis 'kubectl exec $P -- cat a' > /tmp/x; ssh isis 'cat a > /root/b'"),
        ["Changed files · /root/b · [isis]"]
    );
}

/// The repository is told by where it ran.
#[test]
fn a_push_and_a_script_say_where_they_ran() {
    let dir = |command: &str| {
        let ran = reader::project::read(command).expect("reads");
        let steps = reader::shell_files::trace(&ran, Some("/home/example/Code"), "/home/example");
        steps.steps.iter().flat_map(of).find_map(|act| act.dir)
    };
    assert_eq!(
        dir("cd r && git push -q").as_deref(),
        Some("/home/example/Code/r")
    );
    assert_eq!(
        dir("cd r && ./deploy.sh").as_deref(),
        Some("/home/example/Code/r")
    );
    assert_eq!(dir("cd r && systemctl restart a"), None);
    assert_eq!(dir("ssh isis 'cd /srv && ./deploy.sh'"), None);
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
        "kubectl apply --dry-run=client -f a.yaml; helm upgrade a b --dry-run",
        "rsync -a --dry-run a isis:/srv; ./deploy.sh --dry-run",
        "task done -h; gh run rerun --help; bash -n deploy.sh",
        "adb shell 'uiautomator dump /sdcard/ui.xml; cat /sdcard/ui.xml'",
        "ssh isis 'grep -F -- --apply x'",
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
        Some("Created draft in Gmail")
    );
    assert_eq!(did("mcp__claude_ai_Gmail__get_thread"), None);
    assert_eq!(did("SendMessage").as_deref(), Some("Sent a message"));
    assert_eq!(did("Read"), None);
}
