#!/usr/bin/env bash
# Claude Code PostToolUse hook: after a session touches the memory directory, tell
# it about any index line not yet committed whose memory has no `role:`, and
# about any memory that carries no stamp.
#
# commit-msg refuses this only for a session committing its own memory; most
# leave theirs to the nightly, which only warns. Bash is watched too: sessions
# edit memories with `sed` and heredocs. Never blocks; silent when all is judged.
set -euo pipefail

# The project directory Claude Code keeps for ~/Code: its path with `/` as `-`.
PROJECT="projects/$(sed 's#/#-#g' <<< "$HOME/Code")"
MEMORY="$HOME/.claude/$PROJECT/memory"
input="$(cat)"
case "$(jq -r '.tool_name // empty' <<< "$input")" in
  Write | Edit)
    path="$(jq -r '(.tool_response.filePath // .tool_input.file_path) // empty' <<< "$input")"
    [[ $path == "$MEMORY"/* ]] || exit 0
    ;;
  Bash)
    command="$(jq -r '.tool_input.command // empty' <<< "$input")"
    [[ $command == *"$MEMORY"* || $command == *MEMORY.md* || $command == *"$PROJECT/memory"* ]] || exit 0
    ;;
  *) exit 0 ;;
esac

REPO="${MEMVIEW_REPO:-$(cd "$(dirname "$0")/.." && pwd)}"
[[ -f $MEMORY/MEMORY.md ]] || exit 0

# The tool as the checkout built it, else as the refresh plan installed it.
tool() {
  local built="$REPO/target/release/$1"
  if [[ -x $built ]]; then echo "$built"; else echo "$HOME/.local/bin/$1"; fi
}

notes=()

UNJUDGED="$(tool memory-unjudged)"
if [[ -x $UNJUDGED ]]; then
  before="$(mktemp)"
  trap 'rm -f "$before"' EXIT
  git -C "$HOME/.claude" show "HEAD:$PROJECT/memory/MEMORY.md" > "$before" 2>/dev/null || : > "$before"
  if ! names="$("$UNJUDGED" --before "$before" --dir "$MEMORY" < "$MEMORY/MEMORY.md")" && [[ -n $names ]]; then
    notes+=("These memories have an index line not yet committed and no \`role:\` in their frontmatter: $(paste -sd, - <<< "$names" | sed 's/,/, /g'). Add \`role: tripwire\` (read before the moment) or \`role: pointer\` (looked up when needed) to each — see feedback_pointer_or_tripwire. An unjudged indexed memory is held from demotion forever.")
  fi
fi

# A memory written by a heredoc or a script carries no stamp, and memory-lint
# fails on it for whoever commits next, or for the nightly. An older build of
# the tool does not know `--missing` and exits 2 with nothing on stdout.
STAMPED="$(tool memory-stamped)"
if [[ -x $STAMPED ]]; then
  if ! names="$("$STAMPED" --missing --dir "$MEMORY" 2>/dev/null)" && [[ -n $names ]]; then
    notes+=("These memories carry no \`modified:\` or \`originSessionId:\` stamp: $(paste -sd, - <<< "$names" | sed 's/,/, /g'). Stamp them now: \`cd $REPO && nix develop -c cargo run --release --quiet --bin memory-stamp -- --apply\` finds the session that wrote each in the transcripts and writes both fields. The Write tool stamps a memory for you; a heredoc, \`sed\` or a script does not.")
  fi
fi

((${#notes[@]})) || exit 0
jq -n --arg note "$(printf '%s\n\n' "${notes[@]}")" '{hookSpecificOutput: {hookEventName: "PostToolUse", additionalContext: $note}}'
