---
allow: crates/fsim-core/src/decision/**, crates/fsim-core/src/config/decision.rs, config/decision.json, crates/fsim-core/tests/new_stalemate.rs, crates/fsim-core/tests/determinism.rs
---
# m8-002: stalemate escape for the ball carrier (stuck ball)

Goal: remove the "hold the ball in place for 5+ s" stalemate. Validation (`fsim validate`) shows
a red pathology «Залипание» (ball within 3 m of the boundary, not dead): 16-21 s, limit 8 s.

Diagnosis (already done, do not redo): in these episodes the carrier (usually a winger on the
touchline) chooses `Kind::Shield` over and over (about 4 decisions/s, ~45% of all decisions
in a match are Shield). Forward passes have near-zero lane clearance and `low_success_penalty`
(`utility.low_success_penalty`) makes them worse than `shield`, whose only drag is
`utility.hold_cost_per_s * held_s` (linear, 0.023/s). Raising `hold_cost_per_s` alone halves
stuck time but inflates passes (1030 -> 1350) and ping-pong (11 -> 17), so the fix must make
the carrier *leave* the stalemate in a useful way, not just punish holding.

Requirements: REQ-M8-002

Read first: `docs/agents/codemap.md` (decision section), `crates/fsim-core/src/decision/eval.rs`
(`evaluate_shield`, `evaluate_dribble`, pass evaluation), `decision/candidates.rs`,
`decision/mod.rs` (`Ctx.held_s`, `decide_with_intent`), `config/decision.rs` `utility` section.
`live_match.rs` and `decision_flow.rs` are NOT in `allow`: do not edit them.

Design:
1. Config (`utility`, with range checks + `config/decision.json`, no magic numbers):
   `shield_max_s` (default 2.5, range 1.0..8.0): a carrier that has held the ball longer than
   this no longer treats `Shield` as a stable option: its utility gets an extra penalty
   `shield_overstay_per_s * (held_s - shield_max_s)` (`shield_overstay_per_s` default 0.15,
   range 0.0..1.0). This is an escalating cost, not a ban, so a pressed keeper or a
   time-wasting end game can still hold.
2. Escape quality: when `held_s > shield_max_s`, the `low_success_penalty` is waived for
   *safe* options so the carrier has something to move to: any pass whose success
   probability `p >= escape_min_p` (`escape_min_p` default 0.55, range 0.3..0.9) AND which does
   not go forward past the carrier by more than `escape_back_ok_m` is evaluated without the
   penalty (backward/lateral outlets). Dribble candidates are untouched.
3. Everything stays inside `decision/**` and the config; no style-specific branches
   (AGENTS.md: do not encode style-vs-style outcomes).
4. Zero allocations in the tick loop; deterministic math only.

Tests `crates/fsim-core/tests/new_stalemate.rs`:
1. Unit-level: build a `Ctx`-level scenario through the public decision API (follow how
   `tests/decision.rs` does it) with a carrier on the touchline, forward lanes blocked, one
   free lateral teammate. With `held_s = 0.5` the chosen kind may be `Shield`; with
   `held_s = 6.0` it must be a pass or dribble (not `Shield`).
2. Config range checks reject out-of-range `shield_max_s`, `shield_overstay_per_s`,
   `escape_min_p`.
3. Behavior: over 4 seeds x 30 simulated minutes, `stats.max_stuck_s <= 12.0` for every seed
   (current baseline reaches 16-21 s over 90 min; use `LiveMatch` like `tests/live_match.rs`).

Acceptance: `fsim batch --n 60 --seed 31000 --style-a balanced --style-b balanced --home
alternate` shows «Залипание» <= 10 s, and pass count per team does not grow by more than 10%
(baseline ~1030), ping-pong not above 14 (baseline 11). Report these three numbers in the
handoff summary. Calibration of other aggregates is NOT part of this task.

Golden hashes: behavior changes, so update `GOLDEN`, `GOLDEN_SCENARIO`, `GOLDEN_MATCH` in
`crates/fsim-core/tests/determinism.rs` (listed in `allow`). If another existing test fails
because its bound was tuned to the old behavior, do NOT edit it: call `handoff` with
`status: blocked` and name the test and the observed value.
