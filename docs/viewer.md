# The viewer

Read-only front end for the Claude memory corpus: markdown with YAML
frontmatter, `[[wikilink]]` references and a curated `MEMORY.md` index.

**Backend** Rust (axum), comrak for markdown; wikilinks and `(file.md)` index
links rewritten to `/m/<name>`.

**Frontend** Angular 22 + Material, zoneless, `frontend/`. Fonts are
self-contained: it must render over the VPN with no third-party fetch.

⚠ **One markdown parser.** A memory's links are parsed once at load
(`MemoryDoc::links`) and `index_links` reads the index, so a page's connections,
the index and the linter all walk comrak's AST. Hand-rolled `find("[[")`
scanners disagreed with comrak and each other — `[[-n "$target"]]` in a shell
snippet was reported as a link. Do not add a fourth.

## Routes

| route | what |
| --- | --- |
| `/` | everything known: the map of subjects, what is new, who reads most |
| `/s/<subject>` | everything known about one subject: its memories by type, most read first |
| `/by/<session>` | what one session reads, most first, and which projects it works in |
| `/search?q=` | the memories that have a word, and which sessions work on files of that name |
| `/m/<name>` | one memory: what it says, who reads it, what it is connected to, and its text |
| `/index` | MEMORY.md, as a session is given it |
| `/doing` | what the fleet's sessions did, turn by turn, and which files each touched (⚠ below) |
| `/reader` | what the reader makes of every shell command the fleet has run |

The first five are one component's (`library.ts`): the map, a list of memories and a
memory each lead to the next, and as many as fit stand side by side — one on a phone,
two on a tablet, three on a laptop. A column that is not on view is kept, so a list is
gone back to where it was left. A memory's address says which list it was opened from
(`?q=`, `?session=`), and by itself it stands beside the list of its subject.

**A search shows the passage that has the word**: the text of its paragraph without
markup, cut between words, the word in bold. Read by comrak and never
pattern-matched: a window cut out of the markdown left one in four with stray
asterisks, and most opened in the middle of a word. The best 50 are sent, as a common
word is in hundreds.

**It weighs what a card shows as well as what the file says** (`Known::search`): by the
file alone, two words read on a card found that memory in half of the tries. And the
name counts once more apart from the text (`rank::NAME`), or the texts that say a word
often come before the memory named for it.

⚠ **`/doing` is not in the menu: opening it takes the site down.** It and `/api/effects`
hold the nightly mine's two exports whole, over 300 MB where the pod may have 256, and
the kernel stops the server.

## Subjects, titles and reads

`src/known.rs` arranges the corpus for a person, where `MEMORY.md` is written for
a session.

- **A memory is about one subject**, which a record beside the corpus says
  (`SUBJECTS_FILE`): `{"subjects": {name: {kind, about, called}}, "memories":
  {memory: subject}, "titles": {memory: title}, "plain": {memory: {of, says}}}`. A session writes it. It is not in the
  memories' own files because those are their authors' to change, and not in this
  repository because it names them.
- **Who reads a memory most is not what it is about.** That was the first design:
  against eighty memories sorted by hand it was right for a third. Most memories are
  lessons any session may need, and belong to none.
- **A memory the record does not name** goes where its links and the memories named
  like it are (`place`). To sort it otherwise, add a line to the record.
- **A description is written for sessions**, so the record may have it in plain words
  (`plain`: `{memory: {of, says}}`), for the lists and the top of its page; what the
  author wrote stands above the text. `of` is the digest of the description the
  sentence was made from, and a description that has changed since is shown itself: a
  plain sentence that outlived its truth would be worse than an obscure one.
- **A title is the memory's name in words**, spelled as the corpus spells them and
  without its subject, which always stands beside it.
- **One read is one session opening a memory on one day.** Opening a long file in
  pieces all afternoon is one; a day on which a session opened more than
  `agents::SWEEP` memories is an audit and is none. Counted in openings, the session
  that tidies the corpus was the top reader of a quarter of it.

The corpus is looked at on every request and read again when a file changed: a live
session writes memories, and staleness would be worse than the look.

## The map

Every subject a circle (`subject-map.ts`), its area the number of its memories, its
colour its kind, and a line to the subject it is closest to. Placed by `d3-force`
(`map-layout.ts`), the same picture each time for the same subjects, so that a place
can be learned.

- **Subjects, not memories.** What this replaced drew a dot for every memory and,
  later, for every group of them: a picture of the corpus and not a way into it.
- **Closest is not most linked.** A big subject links everything a little, so by
  count every line leads to the same few. A tie is its links, by how much oftener two
  subjects link than their sizes explain (`Known::ties`), and the map draws each
  subject's best one.
- **It is as tall as its subjects need**, names included, at the width it is given:
  on a phone the circles keep their size and the map grows. `map-layout.spec.ts`
  holds it to no circle on another and no name on another, at each width.
- **SVG, so the theme reaches it** and every circle is a link: a canvas inherits no
  stylesheet and hides its contents from a keyboard.

## Auth

Nextcloud OAuth2 identity and a stateless HMAC session cookie (no database in
this app). The signed-in owner is the only reader; there is no public link.

**Inert unless configured**: without `SESSION_SECRET` it serves open, which is
dev mode. Configured, `ALLOWED_USERS` is the real gate and fails closed — any
Nextcloud account can complete the OAuth flow. The three auth keys are required
secretKeyRefs: a pod refusing to start beats one starting unguarded.

## Environment

| var | default | meaning |
| --- | --- | --- |
| `MEMORY_DIR` | (required) | corpus directory |
| `BIND_ADDR` | `0.0.0.0:8091` | listen address |
| `STATIC_DIR` | unset | built SPA to serve; unset = API-only |
| `AGENTS_FILE` | unset | mined roster; unset = nobody reads or works on anything |
| `SUBJECTS_FILE` | unset | what each memory is about; unset = pages go by type |
| `DOING_FILE` | unset | mined timeline; held until the file changes |
| `COUSE_FILE` | unset | mined co-use counts |
| `SESSION_SECRET` | unset | enables auth; HMAC key for cookies |
| `NC_BASE_URL` / `NC_CLIENT_ID` / `NC_CLIENT_SECRET` / `NC_REDIRECT_URI` | — | NC OAuth2 client, required once auth is on |
| `NC_INTERNAL_URL` | unset | server-side NC base (cluster Service DNS, sends `Host:` of `NC_BASE_URL`) — the isis hairpin fix |
| `ALLOWED_USERS` | — | comma-separated NC allow-list; fail-closed |

## Deployment

`https://memview.xinutec.org` — isis, over WireGuard, behind Nextcloud sign-in.
Manifests are generated from `kubes/dhall/apps/memview.dhall` → `kubes/memview/k8s/`
in the infrastructure repo, whose `memview/README.md` is the authority, including
why the corpus is a volume and never in the image.

**Only over WireGuard.** The name resolves to isis's WireGuard address, and isis's
front door serves a VPN-only name on that address alone: asked on the public IP,
it answers with another site's certificate and a 404. Sign-in plus allow-list is
still the gate against a VPN peer — any Nextcloud account can complete the flow.

⚠ **A push is not a deploy.** CI builds and pushes on any push to `main`, but
`:latest` is a fixed string nothing watches; `kubectl -n memview rollout restart
deploy/memview` is required. Rolling within seconds of a build picks up the
*previous* image, and Docker Hub's `tag_last_pushed` is not a usable signal. The
authoritative check is the artefact — compare prod's `main-*.js` hash against the
local build. Both pods are briefly Running during a rollout, so read the
replicasets, not `items[0]`.

The corpus does not live here: `scripts/sync.sh` pushes it and the mined
artefacts from the Mac, one way. Mac is root of truth, isis the exposed mirror.

## memory-lint

Static analysis of the corpus (`src/lint.rs`), run by this gate and by the memory
repository's own pre-commit hook: frontmatter shape, dangling and untyped links,
dead paths, memories used together but never linked.

**Severity is a ratchet.** A rule starts as a warning while violations are worked
down, and is promoted to error in a one-word edit at zero. Read the count off
`RULES`.

- **Reachability, not indexing** — every memory must be walkable from `MEMORY.md`
  through links, at any depth, but need not be listed in it.
- **`dangling-link` is an error.** Claude Code's memory instructions allow a link
  to an unwritten memory as a marker for later; the user does not.
- **The world check** (`dead-repo-path`, `unresolvable-code-root`) is the one
  family asking whether the graph is *true* rather than well-formed: it resolves
  every `~/Code/<repo>` against the real checkout root. The exemption is naming
  `~/Archive/<repo>`, so a true positive is fixed by saying where something went,
  never by silencing. Claims are gathered per top-level block — flattening a
  document let one archive banner clear every stale path below it.

## Development

```sh
cd frontend && npm install && npm run build   # once, and after UI changes
MEMORY_DIR=~/.claude/projects/-Users-user-Code/memory \
  STATIC_DIR=frontend/dist/memview-web/browser \
  nix develop -c cargo run
# → http://192.168.1.81:8091
```

`scripts/dev.sh` does the same on `0.0.0.0:8091`; the Mac is headless, so use the
LAN address. `ng serve` in `frontend/` proxies `/api` to `127.0.0.1:8091`.

⚠ **`default-run = "memview"` in `Cargo.toml` is load-bearing.** A second
`src/bin/` target makes plain `cargo run` ambiguous and breaks `dev.sh` silently:
cargo refuses to choose, the dev server never starts, and a *stale* server
answers verification queries with old data.

Rust tests live in `tests/` against the public API, fixtures in
`tests/fixtures/memory/`; inline `#[cfg(test)]` is banned by dev-lint. Writing
them that way found two real bugs in how links were read.

### The gate

```sh
nix run ../dev-lint#gate -- . gate.json   # what the pre-commit hook runs
```

`gate.dhall` is the source and the list of checks; read it there rather than from
a copy here. Each is reported by name rather than as one `&&` chain, so a failure
says which. `gate.json` is rendered from it and committed so the gate needs no
`dhall`; one check re-renders and diffs the two.

⚠ Slow enough to need a backgrounded run, not a foreground default timeout.
