# memview

Two applications over the record a Claude Code fleet leaves behind, and the
crate underneath both.

**The viewer** — read-only web front end for the memory corpus: markdown with
YAML frontmatter, `[[wikilink]]` references and a curated `MEMORY.md` index.
Rust (axum) + Angular 22 Material. Live at `memview.xinutec.org`.

**The console** — front end for the *live* sessions on the Mac: start one, watch
it work, send it instructions.

**The reader** — works out what sessions *did*, from the commands in their
transcripts, without running any. Most of the fleet's file changes never pass
through `Write` or `Edit`, so counting only the tools that announce themselves
undercounts, and undercounts unevenly.

The console links nothing from the viewer. The viewer is read-only on an
internet-facing host; the console spawns subprocesses on the root-of-truth
machine. They share a repository, a toolchain and a gate, and nothing else.

`reader` is the one crate both may link, because it runs nothing and opens
nothing. A fourth member, `bash-oracle`, exists so that stays true: it spawns
bash to check the syntax tree against bash's own parse, and nothing depends on
it but its own report.

## Documentation

| doc | what |
| --- | --- |
| [docs/viewer.md](docs/viewer.md) | routes, subjects, the map, auth, environment, deployment, gate |
| [docs/reader.md](docs/reader.md) | the reading chain, what it refuses, the reports |
| [docs/execution-model.md](docs/execution-model.md) | the syntax layer under the reader: the tree, the printer, the gates |
| [docs/evaluator.md](docs/evaluator.md) | what a command will leave in the files it writes, predicted before it runs and checked after |
| [docs/agent-console.md](docs/agent-console.md) | the console's design and threat model |

Each stage's authoritative explanation is its module doc-comment; the docs carry
decisions and reasons, not a restatement of the code.

⚠ **No figures are written down here.** Coverage rates, corpus sizes and counts
move on their own and each is one `cargo run` away. The reports are the method —
see [docs/reader.md](docs/reader.md#method).

## Run

```sh
cd frontend && npm install && npm run build   # once, and after UI changes
MEMORY_DIR=~/.claude/projects/-Users-user-Code/memory \
  STATIC_DIR=frontend/dist/memview-web/browser \
  nix develop -c cargo run
# → http://192.168.1.81:8091

./scripts/console-upgrade.sh              # build, install, move a RUNNING console onto it
nix run ../dev-lint#gate -- . gate.json   # what the pre-commit hook runs
```

⚠ **Restart the console with `console-upgrade.sh`, never `launchctl kickstart
-k`.** Kickstart sends SIGTERM, the console's deliberate *stop* path, taking
every open session with it. The upgrade signal is SIGUSR2 — `Roster::handover`
`execve`s the binary on the same pid, so the `claude` children never notice.
