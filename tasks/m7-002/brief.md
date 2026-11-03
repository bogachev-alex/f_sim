---
allow: crates/fsim-core/src/telemetry.rs, crates/fsim-core/src/telemetry/**, crates/fsim-core/src/metrics.rs, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/live_match/**, crates/fsim-core/tests/new_pathology.rs, crates/fsim-cli/src/main.rs
---
# m7-002: pathology telemetry (detectors' raw counters)

Goal: the engine records, with zero behavior change, the raw counters for the pathology
detectors of `docs/07-validation.md` §9. Thresholds are NOT decided here (they go into
`targets.json` in m7-004); the core only measures. Same rules as m7-001: fixed arrays, no
allocation in the tick, no RNG, all hashes unchanged. Spec: `docs/07-validation.md` §9 (read
only that).

Requirements: REQ-M7-002

Read first (nothing else): `telemetry.rs` + `telemetry/*.rs` (m7-001: structure, `merge`,
named-const style), `metrics.rs` (`ReversalCounter`, `players_near_ball`, `shape_metrics`),
`live_match/decision_flow.rs` (`max_stuck_s`, `track_pingpong`), `live_match/step.rs` (where
m7-001 samples), `live_match/shots.rs` (goal handling), `world.rs`.

Design: add `telemetry/pathology.rs` with `pub struct PathologyTelemetry` (Clone, Copy, Debug,
PartialEq, Serialize, `new()`, `merge`) and a field `pub pathology: PathologyTelemetry` in
`Telemetry` (merge delegates). Counters (named consts for periods/limits, each with a doc
comment; they are measurement definitions, not tunables):
1. Jitter: sample `ReversalCounter` every `JITTER_PERIOD_S = 0.25` of live play (not dead
   ball) with `JITTER_MIN_SPEED_MS = 1.5`, `JITTER_MIN_ANGLE_DEG = 120`; store `reversals` and
   `samples` per team (sum over that team's 11 players; keepers included, flagged by nothing).
   Extend `ReversalCounter` only if needed to split per team without changing its existing
   behavior/tests.
2. Swarm: once per live second: `players_near_ball(10 m)` -> `swarm_sum: u64`, `swarm_samples:
   u32`, `swarm_hist: [u32; 11]` (0..=9, 10+), `swarm_max: u8`.
3. Ping-pong: histogram of finished back-and-forth chain lengths `pingpong_hist: [u32; 12]`
   (0..=10, 11+), plus the existing `max_pingpong` copied at the end (reuse `track_pingpong`,
   record when a chain breaks and at match end).
4. Stuck ball: ball near a touchline/corner without progress, reuse the existing detector's
   definition: `stuck_hist: [u32; 5]` of episode durations (0-3, 3-6, 6-10, 10-20, 20+ s,
   recorded when an episode ends or at match end) and `max_stuck_s`.
5. Empty zones: once per live second while a team's ball (carried or flight) is in the attacking
   third: `empty_box_samples[def_team]` attacking-third seconds, `empty_box_hits[def_team]`
   seconds in which the defending team has NO outfielder inside the central box zone
   (penalty area, |y| <= `BOX_CENTRE_HALF_WIDTH_M = 9.16`).
6. Unreachable events: `goals_without_shot` (goals not preceded by a registered shot or penalty
   in this possession, own goals excluded; expected 0), `keeper_far_samples[team]` live seconds
   with the keeper more than `KEEPER_FAR_M = 18.0` from his goal line while he is not a restart
   taker, `keeper_samples[team]` live seconds, `long_pass_ok: [u32; 2]` /
   `long_pass_att: [u32; 2]` for passes >= `LONG_PASS_REF_M = 40.0` (derive from existing pass
   hooks).
7. Shape stretch: for the DEFENDING team each live second the `ShapeMetrics.depth` from m7-001's
   sampling: `depth_hist: [[u32; 10]; 2]` (5 m bins, last open) and `stretch_run_max_s:
   [[f32; 3]; 2]` the longest consecutive run with depth above 30, 40, 50 m (`STRETCH_REF_M:
   [f32; 3]`), runs reset on possession change.
8. `fsim match` prints one `патологии A/B:` line per team: jitter rate, mean swarm, max
   ping-pong, max stuck, empty-box share, goals without shot, keeper-far share, long-pass ok
   share, longest stretch run at 40 m.

Tests `tests/new_pathology.rs` (plus pure helper unit tests, e.g. histogram binning):
1. Consistency seeds 1..=3: `swarm_hist` sums to `swarm_samples`; `pingpong_hist` max index
   agrees with `max_pingpong`; `stuck_hist` max bucket agrees with `max_stuck_s`;
   `empty_box_hits <= empty_box_samples`; `long_pass_ok <= long_pass_att`; `depth_hist` sums to
   m7-001's `shape_samples`; `goals_without_shot == 0` over seeds 1..=6 (if not zero: stop and
   report the numbers in `questions`, do not fix gameplay).
2. Synthetic: feed `PathologyTelemetry` samplers a hand-built world: players oscillating
   (reversals counted), 7 outfielders around the ball (swarm 7), no defender in the box
   (empty-box hit).
3. Determinism: same seed -> equal telemetry; `merge` field-wise sum spot check.
4. No behavior change: `result_hash` seeds 1..=3 equal the m7-001 constants (reuse them from
   `tests/new_telemetry.rs` by value), alloc test green; `determinism.rs` untouched.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes; ALL golden hashes unchanged
- full-match time < 0.5 s (note the number); new files < 250 lines each
- seed-1 printed `патологии` lines in the handoff notes

Out of scope: thresholds, batch runner, reports, any behavior change, tuning, config.
