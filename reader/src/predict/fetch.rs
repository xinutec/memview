//! Where `curl` and `wget` save. The shell tables name only the file `-o` takes,
//! which is an attribution; here every file either may leave is found, or the
//! whole call is refused.

/// What a fetch leaves on this machine.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Saved {
    /// Each file an option names: the word that holds the name, and the name.
    pub(super) files: Vec<(usize, String)>,
    /// A file the URL or the server names, in the directory it runs in.
    pub(super) here: bool,
    /// A file these words do not place.
    pub(super) anywhere: bool,
}

/// What `argv` saves, when it is `curl` or `wget`.
pub(super) fn saved(argv: &[String]) -> Option<Saved> {
    let name = argv.first()?.rsplit('/').next()?;
    match name {
        "curl" => Some(curl(argv)),
        "wget" => Some(wget(argv)),
        _ => None,
    }
}

/// curl's one-letter options that take no value.
const CURL_PLAIN: &str = "afGgIikjlLMnNZ#pRSs012346BvVq:";
/// Those that take one and save nothing.
const CURL_VALUED: &str = "ECbdFPHhmUQreXYytzTuAwx";
/// Those whose value is a file written: the output, the cookie jar, the headers.
const CURL_SAVES: &str = "ocD";
const CURL_SAVES_LONG: &[&str] = &[
    "--output",
    "--cookie-jar",
    "--dump-header",
    "--trace",
    "--trace-ascii",
    "--stderr",
    "--etag-save",
    "--libcurl",
    "--hsts",
    "--alt-svc",
];
const CURL_HERE_LONG: &[&str] = &["--remote-name", "--remote-name-all", "--remote-header-name"];
/// A directory for what is saved, and a file of more options.
const CURL_ANYWHERE_LONG: &[&str] = &["--output-dir", "--config"];

fn curl(argv: &[String]) -> Saved {
    let mut saved = Saved::default();
    let mut at = 1;
    // `-` is standard output, a device is no file, and `#` stands for a part
    // of a globbed URL.
    let save = |saved: &mut Saved, at: usize, name: &str| {
        if name.contains('#') {
            saved.anywhere = true;
        } else if name != "-" && !name.starts_with("/dev/") {
            saved.files.push((at, name.to_string()));
        }
    };
    while let Some(word) = argv.get(at) {
        at += 1;
        if word.starts_with("--") {
            let long = word.split('=').next().unwrap_or(word);
            if CURL_SAVES_LONG.contains(&word.as_str()) {
                if let Some(name) = argv.get(at) {
                    save(&mut saved, at, name);
                }
                at += 1;
            } else if CURL_HERE_LONG.contains(&word.as_str()) {
                saved.here = true;
            } else if CURL_ANYWHERE_LONG.contains(&long) || CURL_SAVES_LONG.contains(&long) {
                saved.anywhere = true;
            }
            continue;
        }
        let Some(letters) = word.strip_prefix('-').filter(|letters| !letters.is_empty()) else {
            continue;
        };
        for (offset, letter) in letters.char_indices() {
            if CURL_PLAIN.contains(letter) {
                continue;
            }
            if CURL_SAVES.contains(letter) {
                let rest = &letters[offset + letter.len_utf8()..];
                if !rest.is_empty() {
                    save(&mut saved, at - 1, rest);
                } else if let Some(name) = argv.get(at) {
                    save(&mut saved, at, name);
                    at += 1;
                }
            } else if matches!(letter, 'O' | 'J') {
                saved.here = true;
                continue;
            } else if !CURL_VALUED.contains(letter) {
                // `-K` reads more options from a file, and a letter not known
                // here may do anything.
                saved.anywhere = true;
            }
            break;
        }
    }
    saved
}

/// wget's options that take no value and save nothing.
const WGET_PLAIN: &[&str] = &[
    "-q",
    "--quiet",
    "-nv",
    "--no-verbose",
    "-S",
    "--server-response",
    "--show-progress",
    "--no-check-certificate",
];

/// wget saves the page under the URL's own name unless `-O` names the file, and
/// only the few options listed are known to save nothing else.
fn wget(argv: &[String]) -> Saved {
    let mut saved = Saved::default();
    let mut named = false;
    let mut at = 1;
    while let Some(word) = argv.get(at) {
        at += 1;
        if !word.starts_with('-') || WGET_PLAIN.contains(&word.as_str()) {
            continue;
        }
        let attached = word
            .strip_prefix("--output-document=")
            .or_else(|| word.strip_prefix("-qO"))
            .or_else(|| word.strip_prefix("-O"));
        let Some(attached) = attached else {
            saved.anywhere = true;
            continue;
        };
        named = true;
        let name = if attached.is_empty() {
            at += 1;
            argv.get(at - 1).map(|name| (at - 1, name.as_str()))
        } else {
            Some((at - 1, attached))
        };
        if let Some((at, name)) = name
            && name != "-"
        {
            saved.files.push((at, name.to_string()));
        }
    }
    saved.here = !named;
    saved
}
