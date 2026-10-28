---
allow: crates/fsim-core/tests/new_*.rs
---
# dsh-002: tests for ReversalCounter

Goal: cover `fsim_core::metrics::ReversalCounter` (heading-reversal detector) with new tests.
Requirements: REQ-TEST-001.

Read first (nothing else): `crates/fsim-core/src/metrics.rs` (ReversalCounter), `crates/fsim-core/tests/new_*.rs` do not exist yet; for building a `World` see how `crates/fsim-core/tests/models.rs` has `world_with` (do not edit it).

Change: add ONE new file `crates/fsim-core/tests/new_metrics.rs` with 3 tests:
1. two samples of the same player with opposite velocities (speed 3 m/s) count one reversal;
2. same direction counts none; samples below `min_speed` count none;
3. `samples` counts only pairs where both speeds exceed `min_speed`.
`ReversalCounter::sample(&World, min_speed, min_angle)` takes angle in radians (use 120f32.to_radians()). Set `world.players.vel_x/vel_y` directly.

Acceptance: `verify fast fsim-core` passes; tests are named in the handoff.
Out of scope: any other file.
