---
allow: crates/fsim-core/src/setpieces.rs, crates/fsim-core/src/setpieces/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/team_play.rs, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/setpieces.json, crates/fsim-cli/src/main.rs
---
# m6-006a: restart layouts, throw-ins, goal kicks

Goal: dead-ball restarts look and play like football. While the ball is dead both teams
take restart-specific positions; the taker's choice is restricted to what is legal and
sensible for that restart. This task covers THROW-INS and GOAL KICKS. Corners and aerial
duels are m6-006b, free kicks and penalties m6-006c. Spec: `docs/06-match-rules.md` §1 last
bullet (keeper distribution) and §2 (read only those).

Requirements: REQ-M6-006

Read first (nothing else): `live_match.rs`: `check_out_of_play`, `start_dead`, `update_dead`,
`RestartKind` use, the tick body match on `self.state` (where anchors are set before
`move_players`), `maybe_decide`, `execute_pass`, `MatchStats`; `decision/mod.rs`
(`decide_with_intent`, `IntentBonus` in `decision/intent.rs`: you may NOT add fields to
`Ctx`; extend `IntentBonus`), `decision/candidates.rs` (kinds and how they are generated),
`rules.rs` (`RestartKind`), `config/rules.rs` (pattern for a new config file), `embedded.rs`,
styles (`config/styles/*.json`: `buildup_short`, `directness`, `press_intensity`,
`block_height`, `counter_press`).

Design:
- New `src/setpieces.rs` (+ `setpieces/` submodules; every file < 250 lines; pure functions
  testable without a match). New config `config/setpieces.json` + `config/setpieces.rs`
  (`SetPiecesConfig`, serde deny_unknown_fields, range checks, registered in `Config` and
  `embedded.rs`). Real-world field constants (penalty area 16.5 m deep and 40.32 m wide,
  goal area 5.5 m, throw-in marking distance 2 m) are named `const`s with doc comments;
  everything tunable is config.
- Layout hook: in the tick body, while `state` is `Dead` and `restart_kind()` is `ThrowIn`
  or `GoalKick`, after normal anchors are computed, override anchors of the affected slots
  (fixed arrays, no alloc) via `setpieces::layout(kind, team_taking, point, ...)`; once the
  taker has the ball (state `Carried`) normal positioning resumes (the layout may keep the
  outlets for `layout_hold_s` seconds after the restart, config, to avoid teleport-like
  snaps).
- Throw-in layout (team coordinates, restart point on the touchline): the thrower stays at
  the point; `outlets` (2-3) teammates take: a short option 6-9 m along the line and 4-7 m
  inside, a medium option 12-18 m, a long option 20-28 m ahead and inside; the rest keep
  their normal anchors. Opponents: the nearest 2-3 mark the outlets (stand between outlet
  and the opposing goal side, never closer than the 2 m rule to the thrower); remaining
  opponents keep normal anchors but are clamped to stay >= 2 m from the point.
- Goal-kick layout: the keeper at the 5.5 m spot; own centre-backs spread to the edges of the
  goal area / penalty area width, full-backs wide near the penalty-area corners, defensive
  midfielder drops to 18-25 m; forwards stay high. The OPPONENTS must be outside the penalty
  area until the ball is kicked: opponents' anchors are clamped to the area boundary
  (+ `opp_edge_m` margin); a pressing style (`press_intensity` high) places forwards at the
  edge of the box on the likely receivers, a low block (`block_height` low) retreats toward
  the halfway line. Derive from style parameters, not from style names.
- Restricted decisions: extend `IntentBonus` with `allowed_kinds: u16` (bitmask by
  `decision::Kind as u8`, default all) and `max_pass_m: f32` (default INFINITY). In
  `decide_with_intent`, after candidates are generated, drop those not allowed or beyond
  `max_pass_m` BEFORE the stage-1 cut (swap-remove, no allocation); if nothing remains fall
  back to the best remaining pass (never panic). `live_match` sets the mask only for the
  first decision after a throw-in / goal kick (the decision made by `acquire`'s taker) and
  clears it afterwards.
  - Throw-in: allowed PassFeet, PassSpace, Long (a long throw); `max_pass_m` =
    `throw.base_m + throw.long_throw_gain_m * long_pass_skill`; no Dribble, Shield, Shot,
    Through, Clearance. Ball is thrown: cap the launch speed at `throw.speed_max_ms` and
    increase the angle sigma by `throw.angle_sigma_extra_deg` (config) for these passes.
  - Goal kick: allowed PassFeet, PassSpace, Long, Clearance; no Dribble, Shield, Shot, Through.
    Distance not limited. The keeper's choice (short to a defender versus long) must come out
    of the existing utilities: pressure around the keeper, the `buildup_short`/`directness`
    style terms, interception risk. Do not hard-code a style rule.
- Stats: `MatchStats.restarts: [[u32; 2]; 5]` (by `RestartKind as usize`, by team taking it)
  and `restart_first_pass_ok: [[u32; 2]; 5]` (the first pass after the restart reached a
  teammate). Short/long goal kicks: `goal_kicks_short: [u32; 2]`, `goal_kicks_long: [u32; 2]`
  (short = PassFeet/PassSpace, long = Long/Clearance). `fsim match` prints one line per team
  `стандарты A: ауты X (успешных Y), от ворот X (коротких S, длинных L)`.

Tests `tests/new_setpieces.rs`:
1. Pure throw-in layout: for a point on the left touchline at several x, outlets lie inside
   the pitch, at the configured distances, no opponent within 2 m of the thrower.
2. Pure goal-kick layout: all opponent targets lie outside the penalty area; both centre-backs
   lie at least `cb_spread_m` apart.
3. Decision restriction (like `new_lookahead.rs`): with a throw-in mask the chosen candidate
   kind is never Dribble/Shield/Shot/Through/Clearance over 200 seeds; distance never exceeds
   `max_pass_m`; with the goal-kick mask never Dribble/Shield/Shot/Through.
4. Seeded full matches (seeds 1..=3): throw-ins > 20 and goal kicks > 5 per match in total;
   first-pass completion of throw-ins >= 50% overall; no panic; two runs with the same seed
   give identical stats.
5. Mechanism check (do NOT tune coefficients to pass; if it fails, fix candidate evaluation):
   over seeds 1..=3 a `positional` keeper plays a larger share of short goal kicks than a
   `direct_long_ball` keeper (run both styles as team A against `balanced`).

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- full-match time < 0.5 s; seed-1 printed set-piece lines in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: corners and aerial duels (m6-006b), free kicks and penalties (m6-006c),
kick-off layout, substitutes, viewer, calibration of throw-in / goal-kick frequencies (M8).
