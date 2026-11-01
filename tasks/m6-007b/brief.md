---
allow: crates/fsim-core/src/live_match.rs, crates/fsim-core/src/live_match/**, crates/fsim-core/src/lib.rs, crates/fsim-core/tests/new_keeper.rs, crates/fsim-core/tests/new_keeper_more.rs, docs/agents/codemap.md
---
# m6-007b: split `live_match.rs` and finish the keeper tests

Goal: (A) turn the 3,782-line `live_match.rs` into a root file plus `live_match/*.rs`
submodules WITHOUT any behavior change; (B) add the four keeper tests that m6-007 skipped.
Requirements: REQ-M6-007 (tests only). No new behavior.

## A. Pure move refactor
- Keep `crates/fsim-core/src/live_match.rs` as the module root (types, `LiveMatch` struct,
  `new`, public API, `state_hash`, `PassMode`/`CtxSnapshot`) and add child modules in
  `crates/fsim-core/src/live_match/`. Each child is `use super::*;` + one
  `impl<S: FrameSink> LiveMatch<S> { ... }` block. Child modules see the parent's private
  fields; methods called across modules become `pub(super)` (nothing becomes `pub`).
- Split along the existing section banners (`// ---------- ... ----------`), and split the
  big "часы матча" section (lines ~2306-3184, it holds clock, set pieces, keeper hooks, etc.)
  by topic. Suggested files: `step.rs`, `restarts.rs` (out of play, goals, kick-off, dead
  ball), `contact.rs`, `duels.rs`, `referee_flow.rs`, `decision_flow.rs`, `keeper_flow.rs`,
  `movement.rs`, plus whatever the clock/set-piece code needs (e.g. `clock_flow.rs`,
  `setpiece_flow.rs`). Names are yours; the targets are: root < 800 lines, every child < 700.
- Do the move with a script (python/sed by line ranges), NOT by retyping code: read the line
  ranges with `grep -n` banners, extract them, then fix visibility and imports until it
  compiles. Never paste big blocks into tool calls.
- Preserve comments, order of operations and every identifier. No renames, no reformatting
  beyond `cargo fmt`, no logic edits, no new constants.
- Acceptance for A: every golden hash is UNCHANGED (do not touch `determinism.rs`; the guard
  also blocks it); all existing tests unchanged and green; `tests/alloc.rs` green; seed-1
  `fsim match --seed 1` output byte-identical to before the split (capture it first, compare
  at the end; put the check command and result in the handoff).
- Update the `live_match.rs` line of `docs/agents/codemap.md` to list the new files in one
  or two lines each.

## B. Missing keeper tests (`tests/new_keeper_more.rs`, new file; do not edit `new_keeper.rs`)
Reuse helpers/hooks that `new_keeper.rs` uses (`debug_place_ball`, `debug_place_ball_air`,
`debug_keeper_pos`). If a test needs one more `#[doc(hidden)]` hook, add it in the root file
and say so in the handoff.
1. Pure rush decision (`keeper::rush`): monotone in `t_att - t_gk`; never rush when a
   defender is closer (use the real function signature).
2. 100 seeded 1v1/through-ball placements (attacker near the edge of the area, keeper at the
   bisector): the keeper wins/disrupts between 20% and 80%; a team with a higher `gk_rush`
   (set via `TeamSetup` attributes) wins more than one with a lower value on the same seeds.
   If the real rate is outside the range, STOP and report the measured rate in `questions`
   (status blocked) instead of tuning anything.
3. Goal-kick spread: seeds 1..=4 with `positional`, `gegenpress`, `direct_long_ball`: long
   share of goal kicks differs by at least 0.15 between the most direct and the most
   patient style (aggregate both teams over the seeds; use the `goal_kicks_short/long`
   stats); deterministic repeat. Same rule: if it fails, report the numbers, do not tune.
4. Full matches seeds 1..=3: every tick the keeper holds the ball (state Carried by slot 0)
   he is inside his own penalty area (use `setpieces::in_penalty_area`), except during the
   dead-ball restarts where he is the taker; no panic.

Out of scope: any gameplay/config change, tuning, golden hash updates, new stats, viewer.
Do not touch `config/*`.
