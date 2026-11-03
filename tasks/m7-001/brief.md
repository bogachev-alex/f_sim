---
allow: crates/fsim-core/src/telemetry.rs, crates/fsim-core/src/telemetry/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/live_match/**, crates/fsim-core/tests/new_telemetry.rs, crates/fsim-cli/src/main.rs
---
# m7-001: match telemetry (distributions and physics by player)

Goal: the engine records, with zero behavior change, everything `fsim-analysis` needs for the
distributions and physics-by-position checks of `docs/07-validation.md` §2. All fixed arrays,
no allocation in the tick loop, no RNG use, so every golden hash and every existing output
stays identical. Spec: `docs/07-validation.md` §2 (read only that).

Requirements: REQ-M7-001

Read first (nothing else): `live_match.rs` root (`MatchStats`, `LiveMatch` fields, `new`,
`result_hash`), `live_match/step.rs` (tick body), `live_match/shots.rs` (shot creation where
`stats.shots`/`xg` change; goal handling), `live_match/decision_flow.rs` and
`contact.rs` (pass completion/loss, possession start/end), `metrics.rs` (`shape_metrics`),
`clock.rs` (minute from ticks, added time), `world.rs` (player arrays), `docs/07-validation.md` §2.

Design:
1. New `telemetry.rs`: `#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize)] pub struct
   Telemetry` (no `Default` derive on big arrays if it is awkward: implement `new()`), plus
   `Telemetry::merge(&mut self, other: &Telemetry)` (sums, max for maxima) used by batches
   later. Fields (every array length is a named `pub const` with a doc comment; bin edges are
   named consts, they are measurement constants, not tunables):
   - `goals_by_bucket: [[u32; 7]; 2]` goals by team and match-minute bucket
     (0-15, 15-30, 30-45, 45-60, 60-75, 75-90, 90+; first-half added time counts in bucket 2,
     second-half added time in bucket 6). Minute = match clock minute, not raw ticks.
   - shot map per team: `shot_zone: [[u32; 3]; 2]` (six-yard box, rest of the penalty area,
     outside), `goal_zone: [[u32; 3]; 2]`, `shot_dist_hist: [[u32; 12]; 2]` (3 m bins, last bin
     open), `shot_xg_hist: [[u32; 10]; 2]` (0.05 bins, last open), `shot_xg_goal_hist` same
     shape counting goals. Header and free-kick/penalty shots count like any other shot.
   - passes: `pass_len_hist: [[u32; 8]; 2]` attempts and `pass_len_ok_hist: [[u32; 8]; 2]`
     completed; bins 0-5, 5-10, 10-15, 15-20, 20-30, 30-40, 40-50, 50+ m (from kicker to
     target point at kick time).
   - possessions: `poss_passes_hist: [[u32; 11]; 2]` number of completed passes in a
     possession before it ends (0..=9, 10+), `poss_shot_end: [u32; 2]` possessions that ended
     with a shot, `poss_ticks: [u32; 2]` ticks in possession per team (ball carried or in
     flight from that team).
   - players (22, global slot index): `dist_m: [f32; 22]` distance covered while the match is
     live (not dead ball), `sprints: [u32; 22]` sprints (speed above `SPRINT_SPEED_MS = 7.0`
     named const with doc comment, counted once per run that lasts >= 1 s), `max_speed_ms:
     [f32; 22]`, `live_ticks: u32`.
   - block shape of the DEFENDING team sampled once per game second while play is live:
     `shape_samples: [u32; 2]`, `shape_sum: [[f32; 6]; 2]` (fields of `metrics::ShapeMetrics`
     in order: back_x, front_x, depth, length, width, mean_x), indexed by defending team.
2. Hooks in `LiveMatch`: a `telemetry: Telemetry` field (cheap, `Copy`), updated at the existing
   event points (shot created, goal scored, pass kicked/completed/lost, possession change)
   and once per tick for players. Accessor `pub fn telemetry(&self) -> &Telemetry`. Keep the
   per-tick player update branch-light (loop over 22 with arrays; no allocation, no
   `Vec`). Put the code in `telemetry.rs` as methods taking the pieces they need so the
   `live_match/*` hooks are one-liners.
3. `fsim match` prints one compact line `телеметрия: ...` per team: goals by bucket, shot
   zones, mean outfield distance km, max speed. Optional `--telemetry-json` is NOT needed.

Tests `tests/new_telemetry.rs` (plus unit tests of the pure bucketing helpers):
1. Pure bucketing: minute-to-bucket, distance-to-bin, xG-to-bin, pass-length-to-bin at the
   edges (inclusive/exclusive stated in the helper doc).
2. Consistency on seeds 1..=3 full matches: sum of `goals_by_bucket[k]` == `stats.goals[k]`;
   sum of `shot_zone[k]` == `stats.shots[k]`; sum of `goal_zone[k]` == goals incl. penalty
   goals; sum of `pass_len_hist[k]` == `stats.passes[k]`, `pass_len_ok_hist[k]` ==
   `stats.passes_ok[k]`; sum of `shot_xg_hist[k]` == shots; possessions ended by a shot <=
   `stats.possessions[k]`.
3. Physics sanity on seeds 1..=3: every field player's `dist_m` between 3 km and 20 km over
   a full match; `max_speed_ms` <= the player's body max speed plus a 5% margin; `sprints`
   total > 0; keepers cover less than the average outfielder.
4. Determinism: same seed twice -> `telemetry` equal (`PartialEq`); `merge` of two matches
   equals the field-wise sum (spot-check three fields).
5. No behavior change: `result_hash` of seeds 1..=3 full matches equals the values captured
   BEFORE your change (print them first with a throwaway run, paste them as constants in the
   test with a comment); `tests/alloc.rs` green; do not edit `determinism.rs`.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- ALL golden hashes unchanged; `fsim match --seed 1` stats lines unchanged except the new
  `телеметрия` lines (say so in the handoff)
- full-match time still < 0.5 s (`just budget`-style number in the handoff)
- new code files < 250 lines; if `telemetry.rs` would exceed that, split into `telemetry/*.rs`

Out of scope: pathology detectors (m7-002), batch runner and reports, JSON export, any
change to behavior, config files, tuning.
