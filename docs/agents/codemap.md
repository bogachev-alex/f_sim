# Code map (for agents)

Engine crate `crates/fsim-core/src`:
- `config/` serde configs (physics, positioning, defense, decision, styles, roles, scenarios, xt). `embedded.rs` bundles them for WASM.
- `physics/body.rs` player kinematics; `physics/ball.rs` 3D ball, posts, nets. `arrival.rs` time-to-reach model.
- `positioning/` anchors by formation/phase/style/role, defensive line scatter, steering, `team.rs` (`TeamSetup`).
- `defense/` Hungarian assignment of press/support/cover/mark/zonal duties (`mod.rs`, `hungarian.rs`).
- `decision/` ball-carrier decisions: `candidates.rs` (stage 1), `eval.rs` (stage 2: pass physics, interception, reception, utility), `shot.rs` (xG), `mod.rs` (`decide`, softmax, commit).
- `intent.rs` + `decision/intent.rs` team intent and its utility bonuses; `decision/lookahead.rs` one-move lookahead; `runs.rs` (+`runs/eval.rs`) off-ball runs.
- `team_play.rs` shared team behaviour (phases, anchors, defense, movement). `scenario_sim.rs` scripted-ball stand. `live_match.rs` the match root: ball states Carried/Flight/Loose/Dead, `new`, public API, `state_hash`/`result_hash`, `run_full_match`, stats.
- `live_match/` match sections: `step.rs` (kickoff, tick, runs/intents), `restarts.rs` (out of play, goals, dead ball), `contact.rs`, `duels.rs`, `referee_flow.rs`, `decision_flow.rs`, `keeper_flow.rs`, `setpiece_flow.rs`, `shots.rs`, `movement.rs`, `clock_flow.rs` (halftime, added time), `coach_flow.rs` (subs, style, halftime), `helpers.rs`, `debug.rs`.
- M6 modules:
  - `dynamics/` (`mod.rs` fatigue/confidence/morale/form/effective skills, `model.rs` formulas).
  - `clock.rs` half phases, dead-ball stoppage and added time.
  - `context.rs` `MatchContext` (weather, pitch, home, crowd, stakes, referee).
  - `rules.rs` offside line/flag/measurement and parked players.
  - `referee.rs` foul, call, card and advantage probabilities.
  - `setpieces.rs` + `setpieces/` throw-in, goal kick, corner, free kick and penalty layouts.
  - `aerial.rs` aerial duels and headers.
  - `keeper/` positioning, rush, crosses, distribution.
  - `coach/` substitutions, style shifts, halftime analysis.
  - `live_match/` sections listed above (`step`, `restarts`, `referee_flow`, `clock_flow`, `coach_flow`, `debug`, ...).
- `value.rs` xT grid, `pitch_control.rs`, `skills.rs` composites, `metrics.rs` detectors, `world.rs` SoA state, `rng.rs` streams, `sink.rs` frame sink.

Other crates: `fsim-wasm` (Engine for the viewer, frame layout in `info.rs`), `fsim-cli` (`match`, `shape`, `determinism`, `gen-squads`), `fsim-gen` (squad generator).
- `fsim batch --check-budget`: лучший из двух пакетов, проекция на `batch_cores` против `perf.batch_budget_min` (`fsim-analysis/src/budget.rs`).
- `fsim perf [--update]`: базовая линия `data/perf/baseline.json` и проверка регрессии полного матча и пакета.
- `fsim calibrate [--eval] [--generations N] [--resume]`: CMA-ES по `config/calibration.json`, общие seed на поколение, holdout и чекпоинты в `data/calibration/` (`fsim-analysis/src/calibrate/`).
- `fsim calibrate --eval`: цель текущего конфига на обучающих seed поколения 0 и на holdout без поиска; `--resume` продолжает с `state.json`.
- `wasm-budget`: рецепт `just wasm-budget` + `scripts/wasm-budget.mjs` — p99 и среднее время кадра WASM-движка.

Tests: `crates/fsim-core/tests/*.rs` (positioning, defense, live_match, models, physics, determinism, alloc, config). Viewer tests: `viewer/src/*.test.ts`.

Wasm debug block (intents, candidates, runs) per frame: `crates/fsim-wasm/src/debug.rs`; viewer side `viewer/src/debugDraw.ts`, `debugLabels.ts`.
