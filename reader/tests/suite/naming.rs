//! What an operation is called.

use reader::reading::op_name;
use reader::shell_ops::Op;

/// The word carrying the meaning must not be the one dropped: a command that touches no
/// files, `ping` or `task list`, did not do nothing.
#[test]
fn nothing_says_what_it_is_nothing_about() {
    assert_eq!(op_name(&Op::Nothing), "nothing with files");
}
