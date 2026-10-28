---
name: hot-loop
description: Rules for code on the per-tick path (zero allocations, deterministic). Use when editing live_match, decision, defense, team_play, physics.
---
- No `Vec::new`/`vec!`/`format!`/`String`/`collect`/`Box` per tick. Use fixed arrays (`[T; N]`) and preallocated buffers.
- Sort with `sort_unstable_by` (stable sort allocates above 20 items).
- Debug helpers that allocate (event logs, `explain_decision`) must be behind a flag that is off by default.
- Use `libm::expf/sqrtf/atan2f/...`, never `f32::exp` etc. RNG only via `rng::MatchRng` streams.
- Check with `verify fast fsim-core` (includes `tests/alloc.rs`).
