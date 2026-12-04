//! `grep`, held to what the two `grep`s a session can reach printed:
//! `grep-tools.jsonl`, written by `grep-tools.py` beside it.

use reader::predict::{Files, predict};

const A: &str = "a track $index)\nb^c a+b a?b a|b (x) {y} aa 12 foo_bar  tab\there\n*star\n\nend$\nab\nabab\nA.B\n[k]\nbeta 2\nbeta 2\n";
const B: &str = "one\ntwo\nab\n";

/// What a row's command is predicted to leave in `name`.
fn left(command: &str, name: &str) -> Option<String> {
    let files: Files = [
        ("/repo/a.txt".to_string(), Some(A.to_string())),
        ("/repo/b.txt".to_string(), Some(B.to_string())),
    ]
    .into_iter()
    .collect();
    let parsed = reader::syntax::parse(command).expect("parses");
    predict(&parsed, "/repo", "/home/me", &files)
        .written
        .iter()
        .find(|written| written.path == format!("/repo/{name}"))
        .and_then(|written| written.text.clone())
}

/// Every row's output and status are predicted as both tools gave them or
/// refused, a row the tools disagree on is refused, and the forms marked `must`
/// are predicted.
#[test]
fn grep_prints_what_both_of_the_sessions_greps_print() {
    let (mut wrong, mut refused) = (Vec::new(), Vec::new());
    let mut predicted = 0;
    for line in include_str!("grep-tools.jsonl").lines() {
        let row: serde_json::Value = serde_json::from_str(line).expect("a row");
        let text = |key: &str| row[key].as_str().expect("text").to_string();
        let (flags, pattern, files) = (text("flags"), text("pattern"), text("files"));
        let grep = format!("grep {flags} -- '{pattern}' {files}");
        let (wrapped, plain) = (&row["wrapped"], &row["plain"]);
        let printed = left(&format!("{grep} > out"), "out");
        let passed = left(
            &format!("if {grep} > /dev/null; then echo y > st; else echo n > st; fi"),
            "st",
        );
        let out = |tool: &serde_json::Value| tool["out"].as_str().expect("out").to_string();
        let status =
            |tool: &serde_json::Value| if tool["rc"] == 0 { "y\n" } else { "n\n" }.to_string();
        let checks = [
            (printed, out(wrapped), out(plain)),
            (passed, status(wrapped), status(plain)),
        ];
        for (said, wrapped, plain) in checks {
            match said {
                Some(said) if said == wrapped && wrapped == plain => predicted += 1,
                Some(said) => wrong.push(format!(
                    "{grep}\n  said {said:?}\n  wrapped {wrapped:?}\n  plain {plain:?}"
                )),
                None if row["must"] == true => refused.push(grep.clone()),
                None => {}
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "{} wrong:\n{}",
        wrong.len(),
        wrong.join("\n")
    );
    assert!(refused.is_empty(), "refused:\n{}", refused.join("\n"));
    assert!(predicted >= 60, "only {predicted} predicted");
}
