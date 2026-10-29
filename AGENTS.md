# AGENTS.md

Football-match engine: Rust workspace + TypeScript viewer. Written for autonomous coding agents. Keep your own output terse.

## Project
- `crates/fsim-core` engine (physics, positioning, defense, decision, live_match), `fsim-models`, `fsim-gen` (squads), `fsim-analysis`, `fsim-cli` (bin `fsim`), `fsim-wasm` (browser engine). `viewer/` Vite + TS + Canvas. `config/*.json` every coefficient.
- Spec is Russian (`SPEC.md`, `docs/NN-*.md`). Read only the docs your brief names. `docs/agents/codemap.md` maps modules to files.
- Rust stable edition 2021, TS 7, vitest. `wasm-bindgen` is pinned to 0.2.129.

## Workflow (MUST)
1. Your task is `tasks/<id>/brief.md`. Read it first; it lists goal, files, requirement ids, `allow` globs, acceptance. Do exactly that.
2. Edit only what the brief needs. No drive-by refactors, renames, or reformatting.
3. Check with the `verify` tool: `fast` (add `crate`) while working, `full` once at the end. Do not run raw `cargo`/`just` for checks.
4. Finish with exactly one `handoff` call (it validates, commits on your branch, writes `tasks/<id>/handoff.json`). The handoff `summary` must be at most 600 characters. Then reply in at most 5 lines.
5. Unsure, or the brief needs a dependency, a protected file, or a spec change: call `handoff` with `status: blocked` and put the question in `questions`. Do not guess.

## Rules (MUST)
- No magic numbers: tunable values live in `config/*.json` (serde `deny_unknown_fields` + range checks in `crates/fsim-core/src/config/`). Pure math constants and documented model constants may stay as named `const`s with a doc comment.
- Determinism: randomness only via `rng::MatchRng` streams, transcendental math only `libm::*f`, no `HashMap`/`HashSet` in logic (use `BTreeMap` or arrays), no threads inside a match, no fast-math. Same seed must give the same hash natively and in WASM.
- Hot tick loop: zero allocations (no `Vec::new`, `format!`, `collect`, stable `sort_by`; use arrays and `sort_unstable_by`). `crates/fsim-core/tests/alloc.rs` enforces it.
- Do not encode style-vs-style outcomes. Fix positioning or candidate evaluation instead of adding a scenario rule.
- New code only: files under 250 lines, functions under 40 lines, nesting 3. Do not refactor old code to meet this.
- Existing tests are read-only (the guard blocks edits). Add new test files. Never weaken or skip a test.
- No new dependencies, no `git push`, no history rewrites (the guard blocks them).

## Gotchas
- After any behavior change the golden hashes in `crates/fsim-core/tests/determinism.rs` change. Update them only if the brief lists that file in `allow`.
- A new file under `config/styles`, `config/roles`, `config/scenarios` must also be added to `crates/fsim-core/src/embedded.rs`.
- `viewer/src/generated` is produced by `just gen-types`; never edit it. After touching `fsim-wasm` structs run `verify full`.
- `cargo fmt` rewraps code: re-read a file before an `edit` if you formatted it since.
- Match output for sanity: `cargo run -q --release -p fsim-cli -- match --minutes 90 --seed 1`. Calibration is a later milestone: do not tune coefficients unless the brief says so.

## Token discipline
- Find with `grep`/`glob`, then `read` with `offset`/`limit`. Big files (e.g. `live_match.rs`) must never be read whole.
- Do not re-read a file after editing it. Do not paste command output back. Batch independent tool calls in one message.
- No plan prose and no end-of-task essay: the handoff is the report.

## Git
You are on a branch `feat/<id>` in your own clone. Commit only through `handoff` (Conventional Commits; requirement ids go in the `Refs:` trailer automatically).
