//! What is known, arranged for a person: subjects, titles, readers and ties.

use std::collections::BTreeMap;

use memview::agents::{Agent, Agents};
use memview::known::{Known, Record};
use memview::store::Corpus;

/// A corpus of one-line memories: each a name, and the names its text links.
fn corpus(memories: &[(&str, &str)]) -> Corpus {
    let dir = tempfile::tempdir().expect("a directory");
    for (name, body) in memories {
        std::fs::write(
            dir.path().join(format!("{name}.md")),
            format!("---\nname: {name}\ndescription: about {name}\n---\n{body}\n"),
        )
        .expect("writes");
    }
    Corpus::load(dir.path()).expect("loads")
}

fn record(json: serde_json::Value) -> Record {
    serde_json::from_value(json).expect("a record")
}

/// A session, and on how many days it opened which memories.
fn session(name: &str, opened: &[(&str, usize)]) -> Agent {
    Agent {
        name: name.to_string(),
        opened: opened.iter().map(|(m, n)| (m.to_string(), *n)).collect(),
        ..Default::default()
    }
}

fn known(memories: &[(&str, &str)], agents: Vec<Agent>, subjects: serde_json::Value) -> Known {
    let roster = Agents {
        agents,
        ..Default::default()
    };
    Known::new(corpus(memories), &roster, record(subjects), BTreeMap::new())
}

/// The subject a memory is under, as its page says.
fn subject(known: &Known, name: &str) -> String {
    known.memory(name).expect(name).card.subject
}

fn title(known: &Known, name: &str) -> String {
    known.memory(name).expect(name).card.title
}

#[test]
fn a_memory_is_under_the_subject_the_record_gives_it() {
    let known = known(
        &[("project_river", ""), ("feedback_measure_twice", "")],
        vec![],
        serde_json::json!({
            "subjects": {
                "river": {"kind": "project", "about": "The river."},
                "checking": {"kind": "work", "about": "Finding out."},
            },
            "memories": {"project_river": "river", "feedback_measure_twice": "checking"},
        }),
    );
    assert_eq!(subject(&known, "project_river"), "river");
    let page = known.subject("checking").expect("a subject");
    assert_eq!(
        (page.kind.as_str(), page.about.as_str()),
        ("work", "Finding out.")
    );
    assert_eq!(page.memories.len(), 1);
    assert!(known.subject("nothing").is_none());
}

/// A new memory is in nobody's record. Its links say more than its name, and a
/// memory linked by half the corpus says little.
#[test]
fn a_memory_nobody_has_sorted_goes_where_its_links_and_its_namesakes_are() {
    let known = known(
        &[
            ("project_river_depth", ""),
            ("project_river_speed", ""),
            ("reference_boat_engine", ""),
            ("reference_boat_hull", ""),
            (
                "reference_new",
                "[[reference_boat_engine]] and [[reference_boat_hull]]",
            ),
            ("project_river_colour", ""),
            ("reference_alone", ""),
        ],
        vec![],
        serde_json::json!({
            "subjects": {
                "river": {"kind": "project", "about": ""},
                "boats": {"kind": "tools", "about": ""},
            },
            "memories": {
                "project_river_depth": "river",
                "project_river_speed": "river",
                "reference_boat_engine": "boats",
                "reference_boat_hull": "boats",
            },
        }),
    );
    assert_eq!(subject(&known, "reference_new"), "boats");
    assert_eq!(subject(&known, "project_river_colour"), "river");
    assert_eq!(
        subject(&known, "reference_alone"),
        "reference",
        "nothing says anything, so its type does"
    );
}

/// Every checkout without the private record still has a page to show.
#[test]
fn without_a_record_a_memory_is_under_its_type() {
    let known = known(
        &[("project_river", ""), ("feedback_measure_twice", "")],
        vec![],
        serde_json::json!({}),
    );
    assert_eq!(subject(&known, "project_river"), "project");
    assert_eq!(subject(&known, "feedback_measure_twice"), "feedback");
}

#[test]
fn a_title_is_the_name_in_words_spelled_as_the_corpus_spells_them() {
    let known = known(
        &[
            (
                "reference_ssh_key_for_webkit",
                "WebKit reads the key; ssh does not. WebKit again.",
            ),
            ("feedback_dont_guess", "Don't say don't; don't guess."),
            (
                "reference_ios_library",
                "iOS, iOS; a library, a library, ~/Library, ~/Library",
            ),
            ("project_tt", ""),
        ],
        vec![],
        serde_json::json!({"titles": {"project_tt": "The tea table"}}),
    );
    for (name, as_written) in [
        ("reference_ssh_key_for_webkit", "Ssh key for WebKit"),
        ("feedback_dont_guess", "Don't guess"),
        ("reference_ios_library", "iOS library"),
        ("project_tt", "The tea table"),
    ] {
        assert_eq!(title(&known, name), as_written);
    }
}

/// A subject stands beside its memories' titles, so a title does not repeat what
/// the record says it is called — unless there would be nothing left.
#[test]
fn a_title_leaves_its_subject_out() {
    let known = known(
        &[
            ("project_river", ""),
            ("project_river_sync", ""),
            ("project_river_sync_old_bridge", ""),
            ("project_river_depth", ""),
        ],
        vec![],
        serde_json::json!({
            "subjects": {"river": {"kind": "project", "about": "", "called": ["river sync", "river"]}},
            "memories": {
                "project_river": "river",
                "project_river_sync": "river",
                "project_river_sync_old_bridge": "river",
                "project_river_depth": "river",
            },
        }),
    );
    assert_eq!(title(&known, "project_river"), "River");
    assert_eq!(title(&known, "project_river_sync"), "River sync");
    assert_eq!(title(&known, "project_river_sync_old_bridge"), "Old bridge");
    assert_eq!(title(&known, "project_river_depth"), "Depth");
}

/// One read is one session opening a memory on one day, so reads add up: over the
/// sessions for a memory, over its memories for a subject, and over everything.
#[test]
fn reads_are_days_and_add_up_from_a_memory_to_everything() {
    let known = known(
        &[
            ("project_river", ""),
            ("project_river_depth", ""),
            ("project_hill", ""),
        ],
        vec![
            session("boats", &[("project_river", 5), ("project_river_depth", 1)]),
            session("maps", &[("project_river", 9), ("project_hill", 2)]),
            session("idle", &[]),
        ],
        serde_json::json!({
            "subjects": {},
            "memories": {"project_river": "river", "project_river_depth": "river", "project_hill": "hill"},
        }),
    );
    let reads = |by: &[memview::known::ReadBy]| -> Vec<(String, usize)> {
        by.iter().map(|r| (r.session.clone(), r.reads)).collect()
    };
    let page = known.memory("project_river").expect("a page");
    assert_eq!(page.card.reads, 14);
    assert_eq!(
        reads(&page.readers),
        [("maps".into(), 9), ("boats".into(), 5)]
    );
    let river = known.subject("river").expect("a subject");
    assert_eq!(
        reads(&river.readers),
        [("maps".into(), 9), ("boats".into(), 6)]
    );
    let order: Vec<&str> = river.memories.iter().map(|m| m.name.as_str()).collect();
    assert_eq!(
        order,
        ["project_river", "project_river_depth"],
        "most read first"
    );
    assert_eq!(
        reads(&known.overview().readers),
        [("maps".into(), 11), ("boats".into(), 6)]
    );
}

/// What a memory is connected to has no direction for a reader, and a link
/// written twice, to itself or to nothing is no connection.
/// The page a session's name leads to: its own reads and nobody else's.
#[test]
fn a_session_has_what_it_reads_and_where_it_works() {
    let river = Agent {
        recent_writes: [
            ("boats", 1.0),
            ("river", 4.0),
            ("weather", 0.7),
            ("install.sh", 5.0),
        ]
        .map(|(project, days)| (project.to_string(), days))
        .into(),
        last: "2030-01-02T10:00:00Z".to_string(),
        ..session(
            "river",
            &[("project_river", 2), ("feedback_measure_twice", 3)],
        )
    };
    let known = known(
        &[
            ("project_river", ""),
            ("feedback_measure_twice", ""),
            ("reference_boat", ""),
        ],
        vec![
            river,
            session("boats", &[("project_river", 9), ("reference_boat", 1)]),
        ],
        serde_json::json!({}),
    );
    let page = known.session("river").expect("a session");
    let read: Vec<(&str, usize)> = page
        .memories
        .iter()
        .map(|card| (card.name.as_str(), card.reads))
        .collect();
    assert_eq!(read, [("feedback_measure_twice", 3), ("project_river", 2)]);
    assert_eq!(
        page.works_in,
        ["river", "boats"],
        "not a script beside them, nor where it seldom is"
    );
    assert_eq!(page.last, "2030-01-02T10:00:00Z");
    assert!(known.session("nobody").is_none());
}

#[test]
fn a_memory_is_connected_to_what_it_links_and_what_links_it() {
    let known = known(
        &[
            (
                "project_a",
                "[[project_b]] [[project_b]] [[project_a]] [[project_gone]]",
            ),
            ("project_b", ""),
            ("project_c", "[[project_a]]"),
        ],
        vec![],
        serde_json::json!({}),
    );
    let near: Vec<String> = known
        .memory("project_a")
        .expect("a page")
        .near
        .into_iter()
        .map(|card| card.name)
        .collect();
    assert_eq!(near, ["project_b", "project_c"]);
}

/// A big subject links everything a little. What the map draws for a small one is
/// the subject it links oftener than sizes explain, not the biggest it touches;
/// and fewer than three links say nothing.
#[test]
fn the_closest_tie_is_more_than_size_and_more_than_a_fluke() {
    let mut memories: Vec<(String, String)> = Vec::new();
    let mut of: BTreeMap<String, String> = BTreeMap::new();
    let mut add = |name: String, subject: &str, links: Vec<String>| {
        of.insert(name.clone(), subject.to_string());
        memories.push((name, links.iter().map(|l| format!("[[{l}]] ")).collect()));
    };
    // `big` links 4 of each other subject's memories; `boats` and `river` link
    // each other 4 times too, which for two small subjects is a lot.
    for i in 0..40 {
        let to = match i {
            0..4 => vec![format!("project_river_{i}")],
            4..8 => vec![format!("project_boat_{}", i - 4)],
            8..36 => vec![format!("project_hill_{}", i - 8)],
            _ => vec![],
        };
        add(format!("project_big_{i}"), "big", to);
    }
    for i in 0..4 {
        add(
            format!("project_river_{i}"),
            "river",
            vec![format!("project_boat_{i}")],
        );
        add(format!("project_boat_{i}"), "boats", vec![]);
    }
    for i in 0..28 {
        add(format!("project_hill_{i}"), "hill", vec![]);
    }
    add(
        "project_moon_0".into(),
        "moon",
        vec!["project_hill_0".into(), "project_hill_1".into()],
    );
    let borrowed: Vec<(&str, &str)> = memories
        .iter()
        .map(|(name, body)| (name.as_str(), body.as_str()))
        .collect();
    let known = known(&borrowed, vec![], serde_json::json!({"memories": of}));
    let ties = known.overview().ties;
    let drawn: Vec<(&str, &str)> = ties
        .iter()
        .filter(|tie| tie.closest)
        .map(|tie| (tie.a.as_str(), tie.b.as_str()))
        .collect();
    assert!(drawn.contains(&("boats", "river")), "{drawn:?}");
    assert!(!drawn.contains(&("big", "river")), "{drawn:?}");
    assert!(
        ties.iter().all(|tie| tie.a != "moon" && tie.b != "moon"),
        "two links are no tie: {ties:?}"
    );
}

#[test]
fn what_was_learned_lately_is_the_newest_written_first() {
    let dir = tempfile::tempdir().expect("a directory");
    for (name, created) in [
        ("project_old", "created: 2026-01-01T00:00:00Z"),
        ("project_new", "created: 2026-03-01T00:00:00Z"),
        ("project_undated", "modified: 2026-04-01T00:00:00Z"),
    ] {
        std::fs::write(
            dir.path().join(format!("{name}.md")),
            format!("---\nname: {name}\nmetadata:\n  {created}\n---\n"),
        )
        .expect("writes");
    }
    let known = Known::new(
        Corpus::load(dir.path()).expect("loads"),
        &Agents::default(),
        Record::default(),
        BTreeMap::new(),
    );
    let latest: Vec<String> = known
        .overview()
        .latest
        .into_iter()
        .map(|c| c.name)
        .collect();
    assert_eq!(latest, ["project_new", "project_old"]);
}

/// A record that is not there yet is an empty one; one that does not parse is an
/// error, or every memory would quietly fall back to its type.
#[test]
fn a_missing_record_is_empty_and_a_broken_one_is_an_error() {
    let dir = tempfile::tempdir().expect("a directory");
    std::fs::create_dir(dir.path().join("memory")).expect("a corpus");
    std::fs::write(dir.path().join("memory/project_river.md"), "The river.\n").expect("writes");
    let record = dir.path().join("subjects.json");
    let cfg = memview::config::Config {
        memory_dir: dir.path().join("memory").to_string_lossy().into_owned(),
        bind_addr: String::new(),
        auth: None,
        static_dir: None,
        couse_file: None,
        agents_file: None,
        subjects_file: Some(record.to_string_lossy().into_owned()),
        doing_file: None,
        effects_file: None,
        reading_file: None,
    };
    let absent = Known::load(&cfg).expect("loads without one");
    assert_eq!(subject(&absent, "project_river"), "project");
    std::fs::write(&record, r#"{"memories": {"project_river": "river"}}"#).expect("writes");
    let known = Known::load(&cfg).expect("loads");
    assert_eq!(subject(&known, "project_river"), "river");
    std::fs::write(&record, r#"{"memories": {"project_river": "#).expect("writes");
    assert!(Known::load(&cfg).is_err());
}

/// A description is written for sessions; the record may have it in plain words. They
/// stand only for the description they were written from.
#[test]
fn plain_words_stand_until_the_description_changes() {
    let of = |record: serde_json::Value| {
        let known = known(&[("project_river", "")], vec![], record);
        known
            .memory("project_river")
            .expect("a page")
            .card
            .description
    };
    // sha256 of "about project_river", as every fixture here describes itself.
    let plain = |digest: &str| serde_json::json!({"plain": {"project_river": {"of": digest, "says": "Where the river runs."}}});
    assert_eq!(of(plain("3fee0aaf7dcf")), "Where the river runs.");
    assert_eq!(of(plain("000000000000")), "about project_river");
    assert_eq!(of(plain("")), "about project_river");
}

/// What stands on a card can be searched for, though the memory's own file has it in
/// other words. A sentence its page no longer shows finds nothing.
#[test]
fn a_memory_is_found_by_the_words_of_its_card() {
    let known = known(
        &[("reference_ph", "Calibrate it."), ("project_boat", "")],
        vec![],
        serde_json::json!({
            "titles": {"reference_ph": "Acid test"},
            // By the sha256 of the description, as above.
            "plain": {
                "reference_ph": {
                    "of": "7cc6d8681a43",
                    "says": "How sour the water is.",
                },
                "project_boat": {"of": "what it said before", "says": "It leaks."},
            },
        }),
    );
    let found = |query: &str| -> Vec<String> {
        let hits = known.search(query).hits;
        hits.iter().map(|hit| hit.doc.meta.name.clone()).collect()
    };
    assert_eq!(found("acid"), ["reference_ph"]);
    assert_eq!(found("sour water"), ["reference_ph"]);
    assert_eq!(found("calibrate"), ["reference_ph"]);
    assert!(found("leaks").is_empty());
}
