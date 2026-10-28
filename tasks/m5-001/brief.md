---
allow: crates/fsim-core/src/decision/**, crates/fsim-core/src/config/decision.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/decision.json
---
# m5-001: one-move lookahead in stage 2

Goal: pass candidates get `U = U1 + gamma * max U2`, where `U2` is the best follow-up
action of the receiver, so wall passes and pass-into-pass become attractive.
Spec: `docs/03-decisions.md` §4 (read only that section).

Requirements: REQ-M5-001

Read first (nothing else):
- `crates/fsim-core/src/decision/mod.rs` (`decide`, `Ctx`, `Candidate`)
- `crates/fsim-core/src/decision/eval.rs` (`evaluate_pass`, `control_at`, `loss_cost`)
- `crates/fsim-core/src/decision/candidates.rs` (stage-1 heuristic `h`, `lane_gap`, `dist_to_segment`)
- `crates/fsim-core/src/config/decision.rs` (how a section and its range checks are declared)

Change:
1. New file `decision/lookahead.rs`: `pub(super) fn gamma(ctx) -> f32` and
   `pub(super) fn second_move(ctx, c: &Candidate) -> f32`.
   - gamma = lerp(`gamma_min`, `gamma_max`, q) with q = mean(vision, decisions) of the
     passer (`ctx.team.mental[ctx.me]`); return 0 when q < `min_quality` (lookahead off).
   - `second_move` = max over the receiver's follow-ups, evaluated at `c.point` with the
     cheap stage-1 style heuristic (O(1) per option, no flight physics): pass to each other
     teammate except the receiver (including the original passer, which gives the wall
     pass) and a forward carry. Value of an option = xT gain over xT at `c.point`, scaled by
     lane clearance against `ctx.opp_pos`; clamp at 0. Candidates with `c.slot == NO_SLOT`
     or non-pass kinds get 0. Use the receiver's expected position `c.point`, teammates at
     their current positions plus velocity * `horizon_s` (reuse `ctx.mates_vel`).
2. In `decide`, after `eval::evaluate` on each stage-2 candidate:
   `c.u += gamma * c.p * second_move(...)` (the follow-up only happens if the pass succeeds).
   Do this before the dribble-commit bonus. Zero allocations.
3. Config: add section `lookahead` to `config/decision.json` with `gamma_min`, `gamma_max`,
   `min_quality`, `horizon_s`, `lane_ref_m`; struct and range checks in
   `config/decision.rs` (gamma 0..1, min_quality 0..1, horizon 0..2, lane_ref 0.5..10).
   Values: gamma_min 0.4, gamma_max 0.8, min_quality 0.35, horizon_s 0.8, lane_ref_m 4.0.
4. Golden hashes in `tests/determinism.rs` will change: update them, once, after the
   behavior is final (see `.agents/skills/golden-hashes`).
5. New test file `tests/new_lookahead.rs` (use `decision::decide` or an exposed
   `Ctx`-based helper as already used by existing tests; check how `tests/` builds a `Ctx`):
   - with `min_quality` above the passer's quality, utilities equal the no-lookahead values;
   - wall-pass setup: passer A, nearby teammate B, a free forward teammate C behind a
     defender who blocks the direct lane A->C. The utility of passing to B is higher with
     lookahead on than off, and higher than the same pass to a teammate with no onward
     option.
   If building such a `Ctx` needs a small `pub` helper, add it in `decision/` only.

Acceptance (machine-checkable):
- `verify fast fsim-core` passes
- `verify full` passes (alloc test and native/WASM hash included)
- `cargo run -q --release -p fsim-cli -- match --minutes 90 --seed 1` runs and the time per
  90 min stays below 0.5 s (report the number in handoff `notes`)

Out of scope: combo statistics (m5-002), team intent, runs, viewer, any calibration or
tuning of other coefficients.
