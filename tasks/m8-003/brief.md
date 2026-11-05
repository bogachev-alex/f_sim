---
allow: crates/fsim-core/src/positioning/**, crates/fsim-core/src/config/positioning.rs, config/positioning.json, crates/fsim-core/tests/new_support.rs, crates/fsim-core/tests/determinism.rs, crates/fsim-core/tests/new_full_match_golden.rs, crates/fsim-core/tests/new_pathology.rs, crates/fsim-core/tests/new_telemetry.rs
---
# m8-003: support options around the ball carrier

Goal: the carrier almost never has a safe pass because teammates do not offer themselves.
Measured (balanced vs balanced, 4 seeds x 90 min, sampled every 2 s while a field player
carries the ball, via `LiveMatch::explain_decision()` and `world.players`):
- teammates within 15 m of the carrier: 1.4 on average (opponents within 10 m: 2.5);
- best available ground/long pass has estimated success p >= 0.8 in only 3% of decisions,
  p <= 0.4 in 63%;
- chosen passes: 76% are ground passes to feet, 30% of them are intercepted, accuracy 0.51
  (expected 0.60); overall accuracy 0.41 (target >= 0.75).
Estimates are roughly calibrated, so the shortage of open teammates is real. Tuning pass
physics (`pass.defender_react_s`, `receive_speed_ms`, `intercept_softness_s`) moves accuracy
only 0.40-0.47: not the lever. Positioning has only a mild lateral pull to the ball
(`attack.ball_lateral_k` 0.2) and no "offer yourself" behavior.

Requirements: REQ-M8-002

Read first: `docs/agents/codemap.md` (positioning), `crates/fsim-core/src/positioning/anchors.rs`
and the files it calls, `config/positioning.json` `attack`, `crates/fsim-core/src/config/positioning.rs`.
Do not edit `decision/**`, `defense/**`, `live_match*`.

Design:
1. Attack-phase anchor adjustment (own team in possession, ball carried by a field player):
   the `support_count` (default 3) outfield teammates closest to the carrier, excluding the
   carrier and keeper, move their anchor towards a support point: a point at distance
   `support_dist_m` (default 14, range 8..25) from the carrier, on the side that maximises
   distance to the nearest opponent, preferring not behind the ball line by more than
   `support_back_m` (default 6). The pull is a blend `support_weight` (default 0.6, range
   0..1) between the original anchor and the support point, so the formation shape survives.
   Slots are assigned deterministically (sort by distance with `sort_unstable_by`, ties by
   slot index). No two supporters share a point (spread them by angle `support_spread_deg`
   default 40, range 10..90).
2. All new numbers in `config/positioning.json` with serde range checks; embedded config
   updated if needed (`embedded.rs`).
3. Determinism and zero allocation in the tick loop (arrays, no Vec). No style-specific
   branches (a style may scale `support_weight` only through existing style parameters, e.g.
   an existing `positional`-like field, if one is already read by anchors.rs; otherwise do
   not).

Tests `crates/fsim-core/tests/new_support.rs`:
1. Config range checks for the new keys.
2. Unit-level: a hand-built attack scene (use how `tests/positioning.rs` builds scenarios):
   with the ball carried, the 3 supporters end up closer to the carrier than before (compare
   to `support_weight = 0`), none outside the pitch, anchors distinct.
3. Behavior (2 seeds x 30 min): mean teammates within 15 m of the carrier (sampled every
   2 s, field-player carrier) >= 2.4 (baseline 1.4).

Acceptance (report in the handoff summary; use `fsim batch --n 60 --seed 31000 --style-a
balanced --style-b balanced --home alternate`): pass accuracy up from 0.41 by at least 0.05;
ping-pong not above 9 (baseline 7); stuck ball not worse than 17 s (baseline 14-17).

Goldens: behavior changes, so update the hash constants in `determinism.rs`,
`new_full_match_golden.rs`, `new_pathology.rs`, `new_telemetry.rs` (all in `allow`). If any
other existing test fails, do NOT edit it: `handoff` with `status: blocked`, naming the test
and observed value. Run `verify full` with no early stop: all test binaries must be checked.
