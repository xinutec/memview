//! What a command makes of a file it is not shown.

use reader::predict::{Files, Made, Prediction, Step, Why, predict};

const TEXT: &str = "# one\n\none two one\n## End\nlast one\n";

fn run(script: &str, files: &Files) -> Prediction {
    let tree = reader::syntax::parse(script).expect("parses");
    predict(&tree, "/repo", "/home/me", files)
}

/// What `script` leaves in `a.md`, which held [`TEXT`].
fn left(script: &str) -> String {
    let files = Files::from([("/repo/a.md".to_string(), Some(TEXT.to_string()))]);
    let found = run(script, &files);
    let sure = found.written.into_iter();
    let mut written = sure.chain(found.conditional.into_iter().map(|file| file.written));
    let file = written.find(|file| file.path == "/repo/a.md");
    file.unwrap_or_else(|| panic!("{script}: {:?}", found.unfollowed))
        .text
        .expect("a text")
}

/// What is said of `a.md` by a run that is not shown it.
fn said(script: &str) -> Option<reader::predict::Described> {
    let found = run(script, &Files::new());
    found
        .described
        .into_iter()
        .find(|it| it.path == "/repo/a.md")
}

fn python(body: &str) -> String {
    format!("python3 - <<'E'\nimport re\np = 'a.md'\ns = open(p).read()\n{body}\nE")
}

/// A description written back as a program: one line for each step, whatever language it
/// was made in.
#[derive(Default)]
struct Back {
    lines: Vec<String>,
}

impl Back {
    fn program(made: &Made) -> String {
        let mut back = Self::default();
        let text = back.value(made);
        let lines = back.lines.join("\n");
        format!(
            "python3 - <<'E'\nimport re\nt = open('a.md').read()\n{lines}\nopen('a.md', 'w').write({text})\nE"
        )
    }

    fn value(&mut self, made: &Made) -> String {
        match made {
            Made::Old(_) => "t".to_string(),
            Made::Text(text) => format!("{text:?}"),
            Made::Place(at) => at.to_string(),
            Made::Step(step, _) => {
                let made = self.step(step);
                self.lines.push(format!("t{} = {made}", self.lines.len()));
                format!("t{}", self.lines.len() - 1)
            }
        }
    }

    fn step(&mut self, step: &Step) -> String {
        match step {
            Step::Join(parts) => {
                let parts: Vec<String> = parts.iter().map(|part| self.value(part)).collect();
                parts.join(" + ")
            }
            Step::Replace { of, old, new, most } => {
                let most = most.map_or(String::new(), |most| format!(", {most}"));
                let (of, old, new) = (self.value(of), self.value(old), self.value(new));
                format!("{of}.replace({old}, {new}{most})")
            }
            Step::Pattern {
                of,
                pattern,
                flags,
                template,
                most,
            } => {
                let of = self.value(of);
                format!("re.sub({pattern:?}, {template:?}, {of}, {most}, {flags})")
            }
            Step::Cut { of, from, to } => {
                let mut side = |side: &Option<Made>| side.as_ref().map(|at| self.value(at));
                let (from, to) = (side(from), side(to));
                let of = self.value(of);
                format!(
                    "{of}[{}:{}]",
                    from.unwrap_or_default(),
                    to.unwrap_or_default()
                )
            }
            Step::Find {
                of,
                passage,
                from,
                last,
            } => {
                let name = if *last { "rindex" } else { "index" };
                let (of, passage) = (self.value(of), self.value(passage));
                let from = from.as_ref().map(|at| format!(", {}", self.value(at)));
                format!("{of}.{name}({passage}{})", from.unwrap_or_default())
            }
            Step::Plus(one, other) => format!("{} + {}", self.value(one), self.value(other)),
            Step::Minus(one, other) => format!("{} - {}", self.value(one), self.value(other)),
            Step::Trim {
                of,
                start,
                end,
                these,
            } => {
                let name = match (start, end) {
                    (true, true) => "strip",
                    (true, false) => "lstrip",
                    _ => "rstrip",
                };
                let these = these.as_ref().map(|these| format!("{these:?}"));
                format!("{}.{name}({})", self.value(of), these.unwrap_or_default())
            }
            Step::Script { .. } => panic!("a script is written back by itself"),
        }
    }
}

/// The law: what is said of a file nobody has shown, done to the text it held, is what the
/// command leaves when it is shown.
#[test]
fn a_description_written_back_does_the_same() {
    for script in [
        "cat >> a.md <<'E'\nmore\nE".to_string(),
        "echo a >> a.md; printf 'b\\n' >> a.md".to_string(),
        python("open(p, 'w').write(s.replace('one', '1'))"),
        python("s = s.replace('one', '1', 1)\ns = s.replace('two', '2', -1)\nopen(p, 'w').write(s)"),
        python("s += 'more\\n'\nopen(p, 'w').write('top\\n' + s)"),
        python("open(p, 'w').write(f'{s}more {1 + 1}\\n')"),
        python("open(p, 'a').write('more\\n')"),
        python("f = open(p, 'w')\nf.write('top\\n')\nf.write(s)\nf.write('end\\n')"),
        python("i = s.index('## End')\nopen(p, 'w').write(s[:i] + 'new\\n' + s[i:])"),
        python("i = s.index('one', s.index('two')) + len('one')\nopen(p, 'w').write(s[:i] + '!' + s[i:])"),
        python("i = s.rindex('one')\nj = s.index('\\n', i)\nopen(p, 'w').write(s[:i - 1] + s[j:])"),
        python("open(p, 'w').write(s[2:-1].strip() + s.rstrip('\\n') + s.lstrip('# '))"),
        python("s = re.sub(r'(?m)^(#+) (\\w+)', r'\\1 <\\2>', s, count=1)\nopen(p, 'w').write(s)"),
        python("s, n = re.subn('ONE', '1', s, flags=re.I)\nopen(p, 'w').write(s)"),
        python("s = re.compile(r'o(n)e').sub(r'\\1', s, 2)\nopen(p, 'w').write(s)"),
        python("def rep(a, b):\n    global s\n    assert s.count(a) == 1, a\n    s = s.replace(a, b)\nrep('two', '2')\nrep('last', 'final')\nopen(p, 'w').write(s)"),
        python("for a, b in [('one', '1'), ('two', '2')]:\n    s = s.replace(a, b)\nwith open(p, 'w') as f:\n    f.write(s)"),
        "python3 -c \"from pathlib import Path; p = Path('a.md'); p.write_text(p.read_text().replace('two', '2'))\"; echo end >> a.md".to_string(),
    ] {
        let said = said(&script).unwrap_or_else(|| panic!("not described: {script}"));
        assert_eq!(left(&Back::program(&said.text)), left(&script), "{script}");
    }
}

/// `sed` and `perl` are kept as the command gives them.
#[test]
fn a_script_over_the_lines_is_kept_as_it_is() {
    for (script, argv) in [
        (
            "sed -i '' -E 's/o(n)e/\\1/g; 2d' a.md",
            &["sed", "-i", "", "-E", "s/o(n)e/\\1/g; 2d", "a.md"][..],
        ),
        (
            "perl -0pi -e 's/one\\n/1/' a.md",
            &["perl", "-0pi", "-e", "s/one\\n/1/", "a.md"],
        ),
    ] {
        let said = said(script).expect("described");
        let Made::Step(step, _) = &said.text else {
            panic!("{said:?}");
        };
        let Step::Script { argv: kept, .. } = &**step else {
            panic!("{said:?}");
        };
        assert_eq!(kept, argv);
    }
}

/// The passages a command says it puts in place of others are the same whatever language
/// it says them in.
#[test]
fn passages_are_told_whatever_the_language() {
    type Passages = Vec<(&'static str, &'static str)>;
    let two = [("two", "2")];
    let cases: Vec<(String, Option<Passages>)> = vec![
        ("sed -i '' 's/two/2/' a.md".into(), Some(two.into())),
        ("sed -i.bak -e 's|two|2|g' a.md".into(), Some(two.into())),
        ("perl -pi -e 's/two/2/' a.md".into(), Some(two.into())),
        (
            python("open(p, 'w').write(s.replace('two', '2'))"),
            Some(two.into()),
        ),
        (
            python("open(p, 'w').write(re.sub('two', '2', s))"),
            Some(two.into()),
        ),
        (
            "sed -i '' -e 's/a\\.b/c&/' -e 's/x/y/' a.md && echo z >> a.md".into(),
            Some(vec![("a.b", "ca.b"), ("x", "y"), ("", "z\n")]),
        ),
        (
            python("i = s.index('## End')\nopen(p, 'w').write(s[:i] + 'new\\n' + s[i:])"),
            Some(vec![("## End", "new\n## End")]),
        ),
        (
            python("i = s.index('## End') + 6\nopen(p, 'w').write(s[:i] + '!' + s[i:])"),
            Some(vec![("## End", "## End!")]),
        ),
        (
            python("open(p, 'w').write('top\\n' + s.rstrip() + '\\nend\\n')"),
            Some(vec![("", "top\n"), ("", "\nend\n")]),
        ),
        // What the command does not say: which text a pattern finds, or lies between.
        ("sed -i '' 's/o.e/1/' a.md".into(), None),
        ("sed -i '' 's/^two/2/' a.md".into(), None),
        ("sed -i '' 's/two/2/I' a.md".into(), None),
        ("sed -i '' '2d' a.md".into(), None),
        (
            python("open(p, 'w').write(re.sub('two', '2', s, flags=re.I))"),
            None,
        ),
        (
            python("i = s.index('one')\nj = s.index('two')\nopen(p, 'w').write(s[:i] + s[j:])"),
            None,
        ),
    ];
    for (script, passages) in cases {
        let said = said(&script).unwrap_or_else(|| panic!("not described: {script}"));
        let passages = passages.map(|all| {
            let own = |(old, new): (&str, &str)| (old.to_string(), new.to_string());
            all.into_iter().map(own).collect::<Vec<_>>()
        });
        assert_eq!(said.passages(), passages, "{script}");
    }
}

/// A file that is described is refused as before, as not read; one that is shown is
/// predicted, and has nothing to describe.
#[test]
fn a_file_described_is_still_not_predicted() {
    let script = python("open(p, 'w').write(s.replace('two', '2'))");
    let found = run(&script, &Files::new());
    assert!(found.written.is_empty());
    assert_eq!(found.unfollowed.len(), 1);
    assert_eq!(found.unfollowed[0].why, Why::NotRead);
    let files = Files::from([("/repo/a.md".to_string(), Some(TEXT.to_string()))]);
    let found = run(&script, &files);
    assert!(found.described.is_empty());
    assert_eq!(found.written.len(), 1);
}

/// What decides on the text, or on something else that may have changed it, is not said.
#[test]
fn what_is_not_followed_is_not_described() {
    for script in [
        python("if 'two' in s:\n    s = s.replace('two', '2')\nopen(p, 'w').write(s)"),
        python("open(p, 'w').write('\\n'.join(l for l in s.split('\\n') if l))"),
        python("open(p, 'w').write(str(len(s)))"),
        python("lines = [s.replace('two', '2')]\nopen(p, 'w').write(lines[0])"),
        python("open(p, 'w').write(s.replace('two', unknown()))"),
        "prettier --write a.md && sed -i '' 's/two/2/' a.md".to_string(),
        "sed -i '' 's/two/2/' a.md && ./fix.sh a.md".to_string(),
    ] {
        assert_eq!(said(&script), None, "{script}");
    }
    // The name of a temporary file is not in the command.
    let random = said("d=$(mktemp -d); echo \"in $d\" >> a.md");
    assert_eq!(random.and_then(|it| it.passages()), None);
    // One nobody has told of the file may have left it alone, and is named.
    let said = said("sed -i '' 's/two/2/' a.md && ./build.sh").expect("described");
    assert_eq!(said.assumed.after, ["build.sh"]);
}

/// Edits one on another are told in a time that does not double with each.
#[test]
fn a_text_used_twice_is_made_once() {
    let body: String = (0..60)
        .map(|at| format!("i = s.index('{at}')\ns = s[:i] + 'x' + s[i:]\n"))
        .collect();
    let said = said(&python(&format!("{body}open(p, 'w').write(s)"))).expect("described");
    assert_eq!(said.passages().map(|all| all.len()), Some(60));
    // More than anybody reads is not described.
    let body = "s = s.replace('a', 'b')\n".repeat(600);
    assert_eq!(
        self::said(&python(&format!("{body}open(p, 'w').write(s)"))),
        None
    );
}
