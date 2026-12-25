//! `sed -i`, followed where sed's regular expressions and Rust's agree.

use reader::predict::sed::{self, Invocation, invocation};

fn argv(words: &[&str]) -> Vec<String> {
    words.iter().map(|w| w.to_string()).collect()
}

fn apply(scripts: &[&str], extended: bool, text: &str) -> Result<String, String> {
    sed::apply(&argv(scripts), extended, false, text)
}

fn one(script: &str, text: &str) -> Result<String, String> {
    apply(&[script], false, text)
}

#[test]
fn in_place_is_read_as_the_hosts_bsd_sed_reads_it() {
    let bsd = invocation(&argv(&["sed", "-i", "", "s/a/b/", "f"])).unwrap();
    assert_eq!(bsd.scripts, vec!["s/a/b/"]);
    assert_eq!(bsd.suffix, None);
    assert_eq!(bsd.operands, vec!["f"]);
    assert_eq!(bsd.fails(), None);

    // GNU's spelling. BSD takes the script as the suffix and the file as the
    // script, then has no file: macOS's sed says "-i may not be used with stdin".
    let gnu = invocation(&argv(&["sed", "-i", "s/a/b/", "f"])).unwrap();
    assert_eq!(gnu.suffix.as_deref(), Some("s/a/b/"));
    assert_eq!(gnu.scripts, vec!["f"]);
    assert!(gnu.operands.is_empty());
    assert!(gnu.fails().is_some());

    // And `-i -e`: the `-e` is the suffix, so the file is kept as `f-e`.
    let dashed = invocation(&argv(&["sed", "-i", "-e", "s/a/b/", "f"])).unwrap();
    assert_eq!(dashed.suffix.as_deref(), Some("-e"));
    assert_eq!(dashed.scripts, vec!["s/a/b/"]);
    assert_eq!(dashed.operands, vec!["f"]);

    let backup = invocation(&argv(&["sed", "-i.bak", "s/a/b/", "f"])).unwrap();
    assert_eq!(backup.suffix.as_deref(), Some(".bak"));

    let joined = invocation(&argv(&[
        "sed", "-Ei", "", "-e", "s/a/b/", "-e", "s/c/d/", "f",
    ]))
    .unwrap();
    assert_eq!(
        joined,
        Invocation {
            scripts: vec!["s/a/b/".to_string(), "s/c/d/".to_string()],
            extended: true,
            quiet: false,
            in_place: true,
            suffix: None,
            operands: vec!["f".to_string()],
        }
    );
}

/// `-n` changes what a rewrite writes, which the evaluator refuses by name;
/// it is read here, because whether sed fails does not depend on it.
#[test]
fn flags_are_read_and_what_is_not_is_refused_by_name() {
    assert!(invocation(&argv(&["sed", "-n", "-i", "s/a/b/p", "f"])).is_ok_and(|it| it.quiet));
    assert!(invocation(&argv(&["sed", "-ni", "", "s/a/b/p", "f"])).is_ok_and(|it| it.quiet));
    assert_eq!(
        invocation(&argv(&["sed", "-i", ""])),
        Err("no script".to_string())
    );
}

#[test]
fn a_substitution_is_applied_per_line_first_match_or_all() {
    assert_eq!(one("s/a/b/", "aa\naa\n"), Ok("ba\nba\n".to_string()));
    assert_eq!(one("s/a/b/g", "aa\naa\n"), Ok("bb\nbb\n".to_string()));
    assert_eq!(one("s/a/b/2", "aaa\n"), Ok("aba\n".to_string()));
    assert_eq!(one("s/A/b/i", "aa\n"), Ok("ba\n".to_string()));
    assert_eq!(
        one("s/a/b/", "a"),
        Ok("b".to_string()),
        "a last line without a newline keeps none"
    );
}

#[test]
fn any_delimiter_and_the_escaped_delimiter_is_itself() {
    assert_eq!(
        one("s|/usr|/opt|", "/usr/bin\n"),
        Ok("/opt/bin\n".to_string())
    );
    assert_eq!(one("s#a\\#b#c#", "a#b\n"), Ok("c\n".to_string()));
    assert_eq!(
        one("s|a\\|b|c|", "a|b\n"),
        Ok("c\n".to_string()),
        "a bare | is a literal in basic syntax"
    );
    assert_eq!(
        apply(&["s|a\\|b|c|"], true, "a|b\n"),
        Ok("c\n".to_string()),
        "and in extended"
    );
}

#[test]
fn basic_syntax_swaps_operators_and_literals() {
    assert_eq!(one("s/(a)/x/", "(a)\n"), Ok("x\n".to_string()));
    assert_eq!(
        one("s/\\(a\\)\\(b\\)/\\2\\1/", "ab\n"),
        Ok("ba\n".to_string())
    );
    assert_eq!(one("s/a+/x/", "a+\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/a\\+/x/", "aaa\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/a\\{2\\}/x/", "aaa\n"), Ok("xa\n".to_string()));
    assert_eq!(one("s/a|b/x/", "a|b\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/a\\&b/x/", "a&b\n"), Ok("x\n".to_string()));
    assert_eq!(
        apply(&["s/(a)(b)/\\2\\1/"], true, "ab\n"),
        Ok("ba\n".to_string())
    );
    assert_eq!(
        apply(&["s/\\(a\\)/x/"], true, "(a)\n"),
        Ok("x\n".to_string())
    );
}

#[test]
fn anchors_and_stars_where_basic_syntax_makes_them_literal() {
    assert_eq!(one("s/^a/x/", "aa\n"), Ok("xa\n".to_string()));
    assert_eq!(one("s/a$/x/", "aa\n"), Ok("ax\n".to_string()));
    assert_eq!(one("s/a^b/x/", "a^b\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/a$b/x/", "a$b\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/*a/x/", "*a\n"), Ok("x\n".to_string()));
    assert_eq!(one("s/\\.ts$/.js/", "a.ts\n"), Ok("a.js\n".to_string()));
}

#[test]
fn the_replacement_expands_the_match_and_groups() {
    assert_eq!(one("s/a/[&]/", "a\n"), Ok("[a]\n".to_string()));
    assert_eq!(one("s/a/\\&/", "a\n"), Ok("&\n".to_string()));
    assert_eq!(one("s/a/$x/", "a\n"), Ok("$x\n".to_string()));
    assert_eq!(one("s/a/b\\nc/", "a\n"), Ok("b\nc\n".to_string()));
    assert_eq!(one("s/a/\\//", "a\n"), Ok("/\n".to_string()));
    assert_eq!(one("s/a/\\1/", "a\n"), Err("group".to_string()));
    assert_eq!(one("s/a/\\Ux/", "a\n"), Err("case conversion".to_string()));
}

#[test]
fn bracket_expressions_are_characters_to_sed() {
    assert_eq!(one("s/[[:space:]]*$//", "a  \n"), Ok("a\n".to_string()));
    assert_eq!(one("s/[^a-c]/x/g", "abcd\n"), Ok("abcx\n".to_string()));
    assert_eq!(one("s/[]a]/x/g", "]a\n"), Ok("xx\n".to_string()));
    assert_eq!(one("s/[\\n]/x/", "a\n"), Err("bracket escape".to_string()));
}

#[test]
fn addresses_select_lines_and_ranges() {
    let text = "a\na\na\na\n";
    assert_eq!(one("2s/a/b/", text), Ok("a\nb\na\na\n".to_string()));
    assert_eq!(one("$s/a/b/", text), Ok("a\na\na\nb\n".to_string()));
    assert_eq!(one("2,3s/a/b/", text), Ok("a\nb\nb\na\n".to_string()));
    assert_eq!(
        one("3,2s/a/b/", text),
        Ok("a\na\nb\na\n".to_string()),
        "an end behind the start is one line"
    );
    assert_eq!(one("/^x/s/a/b/", "xa\na\n"), Ok("xb\na\n".to_string()));
    assert_eq!(
        one("/begin/,/stop/s/a/b/", "a\nbegin a\na\nstop a\na\n"),
        Ok("a\nbegin b\nb\nstop b\na\n".to_string())
    );
    assert_eq!(one("0,/a/s/a/b/", text), Err("address 0".to_string()));
    assert_eq!(one("2!s/a/b/", text), Err("!".to_string()));
}

#[test]
fn several_commands_run_in_order_on_each_line() {
    assert_eq!(one("s/a/b/; s/b/c/", "a\n"), Ok("c\n".to_string()));
    assert_eq!(one("s/a/b/\ns/b/c/", "a\n"), Ok("c\n".to_string()));
    assert_eq!(
        apply(&["s/a/b/", "s/b/c/"], false, "a\n"),
        Ok("c\n".to_string())
    );
    assert_eq!(one("# note\ns/a/b/", "a\n"), Ok("b\n".to_string()));
}

#[test]
fn what_is_not_followed_is_refused_by_name() {
    assert_eq!(one("2y/a/b/", "a\n"), Err("y".to_string()));
    assert_eq!(one("1a text", "a\n"), Err("a text on its line".to_string()));
    assert_eq!(one("s/a/b/w out", "a\n"), Err("s flag w".to_string()));
    assert_eq!(one("s//b/", "a\n"), Err("empty pattern".to_string()));
    assert_eq!(one("s/a*/b/g", "a\n"), Err("empty match".to_string()));
    assert_eq!(one("s/a*/b/", "a\n"), Ok("b\n".to_string()));
    assert_eq!(one("s/a\\|b/x/", "a\n"), Err("alternation".to_string()));
    assert_eq!(
        apply(&["s/a|b/x/"], true, "a\n"),
        Err("alternation".to_string())
    );
    assert_eq!(
        one("s/\\(a\\)\\1/b/", "aa\n"),
        Err("backreference".to_string())
    );
    assert_eq!(one("s/\\<a/b/", "a\n"), Err("word edge".to_string()));
    assert_eq!(one("s/\\ba/b/", "a\n"), Err("word boundary".to_string()));
    assert_eq!(
        one("2s/a/b/", &"a".repeat(5000)),
        Err("long line".to_string())
    );
    assert_eq!(one("s/a/b", "a\n"), Err("unterminated".to_string()));
    assert_eq!(one("y/a/b/", "a\n"), Err("y".to_string()));
}

/// `d`, `a\` and `i\`, held to what macOS's `/usr/bin/sed -i ''` left in the
/// file for each script: the expected texts are its.
#[test]
fn delete_append_and_insert_leave_what_bsd_sed_leaves() {
    let text = "alpha\nbeta\ngamma\nbeta\nlast\n";
    for (script, after) in [
        ("/beta/d", "alpha\ngamma\nlast\n"),
        ("2d", "alpha\ngamma\nbeta\nlast\n"),
        ("$d", "alpha\nbeta\ngamma\nbeta\n"),
        ("2,3d", "alpha\nbeta\nlast\n"),
        ("/alpha/,/gamma/d", "beta\nlast\n"),
        (
            "/beta/a\\\nAFTER",
            "alpha\nbeta\nAFTER\ngamma\nbeta\nAFTER\nlast\n",
        ),
        (
            "/gamma/i\\\nBEFORE",
            "alpha\nbeta\nBEFORE\ngamma\nbeta\nlast\n",
        ),
        ("$a\\\nEND", "alpha\nbeta\ngamma\nbeta\nlast\nEND\n"),
        (
            "1i\\\n  indented top",
            "  indented top\nalpha\nbeta\ngamma\nbeta\nlast\n",
        ),
        ("/beta/a\\\nX\n/beta/d", "alpha\nX\ngamma\nX\nlast\n"),
        ("s/a/A/g;/gamma/d", "AlphA\nbetA\ngAmmA\nbetA\nlAst\n"),
    ] {
        assert_eq!(one(script, text), Ok(after.to_string()), "{script}");
    }
    // After a last line without a newline, BSD and GNU sed append differently;
    // a one-line `a text` is GNU's alone, and a backslash in the text escapes.
    assert!(one("$a\\\nX", "a").is_err());
    assert!(one("a X", text).is_err());
    assert!(one("a\\\nX\\Y", text).is_err());
}

/// GNU's `\s`, `\S`, `\w` and `\W` are refused: the host's sed is BSD's, which
/// reads them as the letters (checked: `printf 'a s_ b' | sed 's/\s/X/'` gives
/// `a X_ b`). Found live: `s/^\(\s*\)notices/&\n\1resting/` inserted nothing.
#[test]
fn a_gnu_class_escape_is_refused() {
    for script in ["s/\\s/X/", "s/^\\(\\s*\\)x/y/", "s/\\w\\+/z/", "s/\\W/z/"] {
        assert!(one(script, "a s_ b\n").is_err(), "{script}");
    }
}

/// `-n` prints only what `p` says; without it a line `p` picks is there twice. `q` ends
/// with the line it picks.
#[test]
fn lines_are_printed_by_number_and_by_pattern() {
    let printed =
        |quiet, script: &str| sed::apply(&argv(&[script]), false, quiet, "one\ntwo\nthree\nfour\n");
    for (quiet, script, out) in [
        (true, "2,3p", "two\nthree\n"),
        (true, "$p", "four\n"),
        (true, "/o/p", "one\ntwo\nfour\n"),
        (true, "/two/,/four/p", "two\nthree\nfour\n"),
        (true, "1p;3p", "one\nthree\n"),
        (true, "s/o/0/;1,2p", "0ne\ntw0\n"),
        (true, "s/o/0/p", "0ne\ntw0\nf0ur\n"),
        (false, "1s/o/0/p", "0ne\n0ne\ntwo\nthree\nfour\n"),
        (true, "2,9p;3q", "two\nthree\n"),
        (false, "2p", "one\ntwo\ntwo\nthree\nfour\n"),
        (false, "2q", "one\ntwo\n"),
        (false, "2d", "one\nthree\nfour\n"),
    ] {
        assert_eq!(printed(quiet, script), Ok(out.to_string()), "{script}");
    }
    assert!(sed::apply(&argv(&["p"]), false, false, "no newline").is_err());
}
