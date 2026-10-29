# Code map (for agents)

Engine crate `crates/fsim-core/src`:
- `config/` serde configs (physics, positioning, defense, decision, styles, roles, scenarios, xt). `embedded.rs` bundles them for WASM.
- `physics/body.rs` player kinematics; `physics/ball.rs` 3D ball, posts, nets. `arrival.rs` time-to-reach model.
- `positioning/` anchors by formation/phase/style/role, defensive line scatter, steering, `team.rs` (`TeamSetup`).
- `defense/` Hungarian assignment of press/support/cover/mark/zonal duties (`mod.rs`, `hungarian.rs`).
- `decision/` ball-carrier decisions: `candidates.rs` (stage 1), `eval.rs` (stage 2: pass physics, interception, reception, utility), `shot.rs` (xG), `mod.rs` (`decide`, softmax, commit).
- `intent.rs` + `decision/intent.rs` team intent and its utility bonuses; `decision/lookahead.rs` one-move lookahead; `runs.rs` (+`runs/eval.rs`) off-ball runs.
- `team_play.rs` shared team behaviour (phases, anchors, defense, movement). `scenario_sim.rs` scripted-ball stand. `live_match.rs` the match: ball states Carried/Flight/Loose/Dead, contact, duels, shots, saves, restarts, stats.
- `value.rs` xT grid, `pitch_control.rs`, `skills.rs` composites, `metrics.rs` detectors, `world.rs` SoA state, `rng.rs` streams, `sink.rs` frame sink.

Other crates: `fsim-wasm` (Engine for the viewer, frame layout in `info.rs`), `fsim-cli` (`match`, `shape`, `determinism`, `gen-squads`), `fsim-gen` (squad generator).

Tests: `crates/fsim-core/tests/*.rs` (positioning, defense, live_match, models, physics, determinism, alloc, config). Viewer tests: `viewer/src/*.test.ts`.

Wasm debug block (intents, candidates, runs) per frame: `crates/fsim-wasm/src/debug.rs`; viewer side `viewer/src/debugDraw.ts`, `debugLabels.ts`.
