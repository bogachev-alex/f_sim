---
allow: crates/fsim-core/src/runs.rs, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/positioning/team.rs, crates/fsim-core/src/config/**, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/decision.json, config/roles/*.json
---
# m5-004: off-ball runs

Goal: attackers make runs (behind the line, overlap, check to the ball) that start when the
ball carrier makes a decision, with offside control, driven by `off_the_ball`,
`anticipation`, `work_rate`, role, style and team intent. Spec: `docs/04-off-ball.md` §4
(read only that section).

Requirements: REQ-M5-003

Read first (nothing else): `live_match.rs`: the tick body around `update_intents` /
`apply_defense` / `steer_carrier` / `move_players` (grep these), `maybe_decide`;
`team_play.rs`: `MoveMods`, `update_anchors` (the offside clamp), `update_team_state`
(`offside_x`); `positioning/team.rs`: `TeamSetup` (mental, skills, slots, role);
`config/roles.rs`; `intent.rs` (`TeamIntent`, `Attack`).

Design:
- New `src/runs.rs` (< 250 lines, add `mod runs;` + `pub use` in `lib.rs`).
  `enum RunKind { Behind, Overlap, Check }`,
  `struct Run { slot: u8, kind: RunKind, target: Vec2 (team coords), start_tick, end_tick }`,
  `struct TeamRuns { active: [Option<Run>; 3] }` (max `runs.max_active`, fixed array).
- Trigger: in `maybe_decide`, after the carrier's decision of kind Dribble/Shield/Pass was
  made (the carrier "raised their head"), call `runs::consider(...)` for the carrier's
  team. Each non-carrier, non-GK outfielder without an active run is a candidate; per
  candidate and kind compute a score:
  - Behind: target = a point `behind_depth_m` beyond the opponent offside line (use
    `world.teams[1-k].offside_x`), lateral at the channel gap between the two nearest
    defenders; needs the runner currently onside (x <= offside line + margin) AND the target
    x limited to `offside_line + behind_overshoot_m` only if the pass would be played
    before the runner crosses: do the offside control as "runner is onside at decision
    time; never start a Behind run from an offside position". Higher score for strikers/wide
    forwards, fast players (`body.max_speed`), high `off_the_ball`.
  - Overlap: for fullbacks/wingers/wide midfielders when the carrier is wide and the
    teammate on the same side is inside of the carrier; target outside and ahead of the
    carrier by `overlap_ahead_m`.
  - Check: target is `check_back_m` toward the ball, for forwards/attacking mids when
    pressured carrier and passing lanes are closed (use `ctx.pressure_at` equivalent or the
    nearest opponent distance to the carrier).
  Score multiplies by `0.5*(off_the_ball + anticipation)` (mental), the role weights
  (below), the style (`directness`, `tempo`), the team intent (e.g. FastBreak/ProgressX
  boosts Behind, Overload boosts Overlap, Recycle boosts Check, SwitchPlay neutral) and a
  threshold `runs.min_score`. Start at most `runs.max_new_per_decision` runs per decision and
  at most `runs.max_active` active. A started run lasts `duration_s` (kind specific, config)
  or until the target is reached, the team loses the ball, or the runner receives the ball.
- Effect: while a run is active, override the runner's anchor with `target` and set
  `mods.urgent[n] = true` (sprint). Cancel the run immediately and drop `urgent` if the
  runner would be offside after the pass is launched is NOT needed (offside is not enforced
  until M6); instead keep the offside clamp: Behind target x is clamped to
  `offside_x + overshoot` (config, may be 0).
  Only attackers on the ball-owning team get runs. Defending team never runs.
- Role weights: add optional `run_bias { behind, overlap, check }` to the role config
  (`#[serde(default)]` = 1.0 each; range 0..2) and set meaningful values in
  `config/roles/` for: line_striker, shadow_striker (behind high), overlapping_fb,
  classic_winger (overlap high), inverted_winger (behind medium, overlap low), target_man,
  false_nine, deep_lying_forward (check high, behind low). Plumb to `TeamSetup` (array of
  3 f32 per slot). No new file in `config/roles` (so `embedded.rs` is unchanged).
- Determinism: no new `Stream` variant. Tie-breaks by slot index. No randomness is
  needed: use `Stream::Dynamics` only if you really need it (document why).
- Counters: `MatchStats.runs_started: [[u32; 3]; 2]` (per team, per kind),
  `runs_received: [u32; 2]` (runner got the ball while the run was active or within 2 s after
  it ended) printed in `fsim match` as `рывки A: за спину X, наложение Y, открывание Z,
  получено W`.
- Expose `pub fn runs(&self, team) -> &TeamRuns` for the viewer (m5-005).
- Config `runs` section in `config/decision.json` with struct + range checks; every number
  in config.

Tests `tests/new_runs.rs`:
1. Behind-run: striker onside, defender line at x=D, carrier in midfield: `consider`
   starts a Behind run whose target x is >= line and <= line + overshoot; an offside
   striker gets no Behind run.
2. Role weights: same situation, replace striker's `run_bias.behind` by 0 -> no run.
3. 20-minute seeded match: all three kinds occur at least once for the team with higher
   `directness`+`tempo`; `runs_received >= 1`; two runs with the same seed give identical
   stats; mean runs per team per minute in [0.3, 6].

Acceptance:
- `verify fast fsim-core` then `verify full` pass (alloc test must pass: fixed arrays only)
- 90-min seed-1 time < 0.5 s; put it and the printed runs line in handoff `notes`
- Golden hashes updated once at the end

Out of scope: real offside rule and flags (M6), viewer (m5-005), player traits
(`runs_in_behind`: traits are not implemented yet), calibration, decision candidates that
target run destinations.
