"""Write grep-tools.jsonl: what the two `grep`s a session can reach print for the
same arguments, for grep.rs.

    python3 reader/tests/suite/grep-tools.py > reader/tests/suite/grep-tools.jsonl

A command's own `grep` is the function Claude Code's shell defines, which runs
the `ugrep` inside the `claude` binary in basic syntax; a `bash -c` child or
`xargs` runs `/usr/bin/grep`. The evaluator cannot tell which one a word reaches
in every case, so a row is predicted only where both agree. `must` rows are
forms the evaluator follows; the rest may be refused but never mispredicted.

`ugrep` searches several files on several threads and prints them in the order
they finish, so a row that prints from two files can change between runs.
"""

import json
import os
import subprocess
import sys
import tempfile

A = (
    "a track $index)\n"
    "b^c a+b a?b a|b (x) {y} aa 12 foo_bar  tab\there\n"
    "*star\n"
    "\n"
    "end$\n"
    "ab\n"
    "abab\n"
    "A.B\n"
    "[k]\n"
    "beta 2\n"
    "beta 2\n"
)
B = "one\ntwo\nab\n"

CLAUDE = os.path.expanduser("~/.local/bin/claude")
WRAPPED = [
    "-G",
    "--ignore-files",
    "--hidden",
    "-I",
    "--encoding=UTF-8",
    "--exclude-dir=.git",
    "--exclude-dir=.svn",
    "--exclude-dir=.hg",
    "--exclude-dir=.bzr",
    "--exclude-dir=.jj",
    "--exclude-dir=.sl",
]

# (flags, pattern, files)
MUST = [
    ("", "beta", "a.txt"),
    ("-c", "beta", "a.txt"),
    ("-v", "beta", "a.txt"),
    ("-n", "a", "a.txt"),
    ("-q", "beta", "a.txt"),
    ("-q", "nothing", "a.txt"),
    ("-c", "nothing", "a.txt"),
    ("-o", "a[a-z]*", "a.txt"),
    ("-x", "beta 2", "a.txt"),
    ("-F", "track $index", "a.txt"),
    ("-cF", "a+b", "a.txt"),
    ("-i", "a.b", "a.txt"),
    ("-l", "beta", "a.txt b.txt"),
    ("", "one", "a.txt b.txt"),
    ("", "^[ab]", "a.txt"),
    ("", "b$", "a.txt"),
    ("-c", "^$", "a.txt"),
    ("-v", "^$", "a.txt"),
    ("-c", "^", "a.txt"),
    ("-c", "", "a.txt"),
    ("", "end\\$", "a.txt"),
    ("", "A\\.B", "a.txt"),
    ("", "a.*b", "a.txt"),
    ("-c", "ab*", "a.txt"),
    ("", "a\\{2\\}", "a.txt"),
    ("", "\\(x\\)", "a.txt"),
    ("", "(x)", "a.txt"),
    ("", "{y}", "a.txt"),
    ("", "a+b", "a.txt"),
    ("", "a?b", "a.txt"),
    ("", "a|b", "a.txt"),
    ("", "[[:digit:]]", "a.txt"),
    ("", "[^a-z]k", "a.txt"),
    ("-E", "a+b", "a.txt"),
    ("-E", "(ab)+", "a.txt"),
    ("-cE", "ab{2}", "a.txt"),
    ("-E", "\\(x\\)", "a.txt"),
    ("-E", "a|b", "a.txt"),
    ("-cE", "a|b", "a.txt"),
    ("-E", "^a|b$", "a.txt"),
    ("-E", "^(ab|be)", "a.txt"),
    ("-E", "^(track|ab)$|star|[|k]]", "a.txt"),
    ("-vE", "^a|^b", "a.txt"),
    ("-iE", "BETA|end", "a.txt"),
    ("-nE", "(x|z)\\)|a\\|b", "a.txt"),
    ("-E", "[[:digit:]|]+|tab", "a.txt"),
    ("-cE", "ab{2}|12", "a.txt"),
    ("", "^\\(ab\\|be\\)", "a.txt"),
    ("-c", "a\\|b", "a.txt"),
    ("-n", "^a b\\|[k|]]\\|end", "a.txt"),
    ("-aE", "ab|end", "a.txt"),
]
MAY = [
    ("", "o", "a.txt b.txt"),
    ("-c", "ab", "a.txt b.txt"),
    ("-h", "ab", "a.txt b.txt"),
    ("-c", "one", "a.txt b.txt"),
    ("-q", "ab", "a.txt b.txt"),
    ("-l", "ab", "a.txt b.txt"),
    ("-c", "track $index", "a.txt"),
    ("", "b^c", "a.txt"),
    ("-o", "$", "a.txt"),
    ("-o", "^$", "a.txt"),
    ("-o", "^", "a.txt"),
    ("", "$", "a.txt"),
    ("-n", "^$", "a.txt"),
    ("-x", "", "a.txt"),
    ("-o", "", "a.txt"),
    ("-v", "", "a.txt"),
    ("-c", "*star", "a.txt"),
    ("-c", "^*star", "a.txt"),
    ("-c", "\\*star", "a.txt"),
    ("-c", "\\(*x\\)", "a.txt"),
    ("-c", "\\(ab\\)*", "a.txt"),
    ("-o", "\\(ab\\)*", "a.txt"),
    ("-c", "x\\{0,\\}", "a.txt"),
    ("-c", "x*", "a.txt"),
    ("-v", "x*", "a.txt"),
    ("-c", ".*", "a.txt"),
    ("-o", ".*", "a.txt"),
    ("-x", ".*", "a.txt"),
    ("-x", "x*", "a.txt"),
    ("-c", "a**", "a.txt"),
    ("-c", "\\(\\)", "a.txt"),
    ("-c", "\\(ab\\)\\1", "a.txt"),
    ("-c", "[a\\]", "a.txt"),
    ("-c", "[]k]", "a.txt"),
    ("-c", "[a-]", "a.txt"),
    ("-c", "[\\d]", "a.txt"),
    ("-c", "\\n", "a.txt"),
    ("-c", "\\t", "a.txt"),
    ("-c", "\\d", "a.txt"),
    ("-c", "\\w\\+", "a.txt"),
    ("-c", "\\s", "a.txt"),
    ("-c", "\\S", "a.txt"),
    ("-c", "\\bab\\b", "a.txt"),
    ("-c", "\\<ab\\>", "a.txt"),
    ("-c", "a\\+b", "a.txt"),
    ("-c", "a\\?b", "a.txt"),
    ("-c", "\\(a\\|\\)b", "a.txt"),
    ("-c", "a\\|", "a.txt"),
    ("-c", "\\|a", "a.txt"),
    ("-c", "\\^c", "a.txt"),
    ("-c", "\\/", "a.txt"),
    ("-c", "\\-", "a.txt"),
    ("-c", "\\&", "a.txt"),
    ("-c", "\\.", "a.txt"),
    ("-c", "\\x41", "a.txt"),
    ("-c", "\\p{Lu}", "a.txt"),
    ("-c", "a.*?b", "a.txt"),
    ("-o", "a.*?b", "a.txt"),
    ("-c", "a{2}", "a.txt"),
    ("-c", "a\\{2", "a.txt"),
    ("-c", "\\(x", "a.txt"),
    ("-c", "x\\)", "a.txt"),
    ("-c", "[k", "a.txt"),
    ("-c", "k]", "a.txt"),
    ("-c", "{", "a.txt"),
    ("-c", "}", "a.txt"),
    ("-c", "a\\{1,2\\}b", "a.txt"),
    ("-o", "a\\{1,2\\}", "a.txt"),
    ("-o", "ab", "a.txt b.txt"),
    ("-no", "ab", "a.txt"),
    ("-on", "a", "a.txt b.txt"),
    ("-ci", "A", "a.txt"),
    ("-io", "a.b", "a.txt"),
    ("-ix", "a.b", "a.txt"),
    ("-xF", "ab", "a.txt"),
    ("-vx", "ab", "a.txt"),
    ("-vc", "ab", "a.txt b.txt"),
    ("-lv", "ab", "a.txt b.txt"),
    ("-l", "nothing", "a.txt b.txt"),
    ("-H", "ab", "a.txt"),
    ("-Hc", "ab", "a.txt"),
    ("-hc", "ab", "a.txt b.txt"),
    ("-hn", "ab", "a.txt b.txt"),
    ("-s", "ab", "a.txt"),
    ("-qv", "ab", "a.txt"),
    ("-F", "", "a.txt"),
    ("-cF", "", "a.txt"),
    ("-oF", "ab", "a.txt"),
    ("-iF", "A.b", "a.txt"),
    ("-nF", "(x)", "a.txt"),
    ("-oE", "ab|a", "a.txt"),
    ("-oE", "a|ab", "a.txt"),
    ("-E", "a$", "a.txt"),
    ("-E", "^a", "a.txt"),
    ("-E", "x$y", "a.txt"),
    ("-E", "b^c", "a.txt"),
    ("-cE", "a?", "a.txt"),
    ("-cE", "(ab)*", "a.txt"),
    ("-cE", "(ab)?c", "a.txt"),
    ("-E", "a{2}", "a.txt"),
    ("-E", "{y}", "a.txt"),
    ("-E", "a{", "a.txt"),
    ("-E", "(x", "a.txt"),
    ("-E", "x)", "a.txt"),
    ("-E", "+b", "a.txt"),
    ("-E", "*star", "a.txt"),
    ("-E", "a||b", "a.txt"),
    ("-E", "(a|)b", "a.txt"),
    ("-E", "(^a|b)", "a.txt"),
    ("-E", "x*|b", "a.txt"),
    ("-E", "a|*b", "a.txt"),
    ("-E", "a|", "a.txt"),
    ("-lE", "one|zz", "a.txt b.txt"),
    ("-E", "()", "a.txt"),
    ("-E", "(a)(b)\\2", "a.txt"),
    ("-E", "\\$", "a.txt"),
    ("-E", "\\{y\\}", "a.txt"),
    ("-E", "a\\+b", "a.txt"),
    ("-E", "a\\|b", "a.txt"),
    ("-E", "[[:space:]]+", "a.txt"),
    ("-oE", "[0-9]+", "a.txt"),
    ("-oE", "[a-z_]+", "a.txt"),
    ("-cE", "\\.", "a.txt"),
    ("-xE", "ab|abab", "a.txt"),
    ("-xE", "(ab)+", "a.txt"),
    ("-xE", "a|ab", "a.txt b.txt"),
    ("-oi", "B", "a.txt"),
    ("-c", "é", "a.txt"),
    ("-c", ".", "a.txt"),
    ("-o", ".", "b.txt"),
    ("-c", "..", "b.txt"),
    ("-o", "..", "b.txt"),
    ("-o", "a*b", "a.txt"),
    ("-o", "b*", "b.txt"),
    ("-o", "ab*", "a.txt"),
    ("-o", "[ab]*", "a.txt"),
    ("-c", "[ab]*c", "a.txt"),
    ("-o", "a.*b", "a.txt"),
    ("-o", "t.*e", "a.txt b.txt"),
]


def run(argv, cwd, executable=None):
    done = subprocess.run(argv, cwd=cwd, capture_output=True, executable=executable)
    return {"out": done.stdout.decode(), "rc": done.returncode}


def main():
    with tempfile.TemporaryDirectory() as cwd:
        for name, text in (("a.txt", A), ("b.txt", B)):
            with open(os.path.join(cwd, name), "w") as f:
                f.write(text)
        for must, rows in ((True, MUST), (False, MAY)):
            for flags, pattern, files in rows:
                args = ([flags] if flags else []) + ["--", pattern] + files.split()
                row = {
                    "must": must,
                    "flags": flags,
                    "pattern": pattern,
                    "files": files,
                    "wrapped": run(["ugrep"] + WRAPPED + args, cwd, executable=CLAUDE),
                    "plain": run(["/usr/bin/grep"] + args, cwd),
                }
                json.dump(row, sys.stdout, ensure_ascii=False)
                sys.stdout.write("\n")


main()
