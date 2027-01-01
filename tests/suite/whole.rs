//! The corpus read from scratch, for the tests that ask what a scan finds.

use std::path::Path;

use memview::agents::{Agents, Roots, scan_resumed};

pub(crate) fn scan(
    projects: &Path,
    sessions: &Path,
    code_root: &str,
    memory_root: &str,
    home: &str,
    generated: &str,
) -> anyhow::Result<Agents> {
    let roots = Roots {
        projects,
        sessions,
        code_root,
        memory_root,
        home,
    };
    let renames = memview::renames::of(Path::new(code_root))?;
    Ok(scan_resumed(roots, generated, None, renames)?.0)
}
