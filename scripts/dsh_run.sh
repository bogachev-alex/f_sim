#!/usr/bin/env bash
# Run one task for the DeepSeek Harness agent in an isolated clone and bring the branch back.
# usage: scripts/dsh_run.sh <task-id> [--effort off|low|high|max] [--base <branch>]
# The brief must be committed on the base branch: tasks/<id>/brief.md (front matter line `allow: glob, glob`).
set -euo pipefail
id="${1:?task id}"; shift || true
effort="low"; base=""
while [ $# -gt 0 ]; do
  case "$1" in
    --effort) effort="$2"; shift 2 ;;
    --base) base="$2"; shift 2 ;;
    *) echo "unknown arg $1" >&2; exit 2 ;;
  esac
done
root="$(cd "$(dirname "$0")/.." && pwd)"
base="${base:-$(git -C "$root" rev-parse --abbrev-ref HEAD)}"
work="${DSH_WORK:-$HOME/dsh-work}/$id"
branch="feat/$id"

git -C "$root" cat-file -e "$base:tasks/$id/brief.md" 2>/dev/null || { echo "tasks/$id/brief.md is not committed on $base" >&2; exit 1; }
rm -rf "$work"; mkdir -p "$(dirname "$work")"
git clone -q --branch "$base" "$root" "$work"
git -C "$work" checkout -q -b "$branch"
# Copy-on-write caches so builds start warm (APFS clonefile; falls back to a plain copy).
for d in target viewer/node_modules; do
  [ -d "$root/$d" ] && cp -Rc "$root/$d" "$work/$d" 2>/dev/null || true
done
allow="$(sed -n 's/^allow:[[:space:]]*//p' "$work/tasks/$id/brief.md" | head -1)"

log="$(dirname "$work")/$id.log"; mkdir -p "$log"  # outside the clone so handoff never commits it
printf '%s\n' "Execute task $id. Read tasks/$id/brief.md first; follow AGENTS.md. Finish with one handoff call." > "$log/prompt.txt"
echo "task $id on $branch (effort $effort, allow: ${allow:-none})"
set +e
attempt=1
while :; do
  ( cd "$work" && env -u HTTPS_PROXY -u HTTP_PROXY -u https_proxy -u http_proxy \
      FSIM_EFFORT="$effort" FSIM_ALLOW="$allow" \
      dsh --profile fsim --json - < "$log/prompt.txt" > "$log/run.$attempt.jsonl" 2> "$log/run.$attempt.err" )
  code=$?
  cp "$log/run.$attempt.jsonl" "$log/run.jsonl"; cp "$log/run.$attempt.err" "$log/run.err"
  # Transient API failure: continue in the same clone, up to 3 attempts.
  # Also retry when the model stopped early: no handoff.json written.
  if [ "$attempt" -lt 3 ] && { { [ "$code" -ne 0 ] && grep -qE "TRANSPORT|SERVER: Service is too busy" "$log/run.$attempt.err"; } || [ ! -f "$work/tasks/$id/handoff.json" ]; }; then
    attempt=$((attempt + 1))
    echo "transport error, retry $attempt"
    printf '%s\n' "Execute task $id. A previous attempt was cut off (network error or an early stop). Run git status and git diff --stat to see what already exists, continue from there (do not redo finished work), read tasks/$id/brief.md only if needed, follow AGENTS.md. Finish with one handoff call." > "$log/prompt.txt"
    continue
  fi
  break
done
set -e
echo "dsh exit $code"
python3 "$root/scripts/dsh_report.py" "$log/run.jsonl" "$work" "$id"
if git -C "$work" rev-parse -q --verify "refs/heads/$branch" >/dev/null && [ "$(git -C "$work" rev-list --count "$base..$branch")" -gt 0 ]; then
  git -C "$root" fetch -q "$work" "$branch:$branch" --force && echo "branch $branch fetched into $root"
fi
exit "$code"
