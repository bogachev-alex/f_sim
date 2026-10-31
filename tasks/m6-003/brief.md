---
allow: crates/fsim-core/src/context.rs, crates/fsim-core/src/context/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/dynamics/**, crates/fsim-core/src/skills.rs, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/context.json, config/dynamics.json, crates/fsim-cli/src/main.rs
---
# m6-003: match context (weather, pitch, home/crowd, stakes, referee profile)

Goal: a `MatchContext` read from config (with CLI overrides) that feeds the models the spec
names. DEFAULT CONTEXT MUST BE NEUTRAL: with defaults the match is bit-identical to today
(golden hashes unchanged). Spec: `docs/01-data-model.md` §7 table (read only that section).

Requirements: REQ-M6-003

Read first (nothing else): `docs/01-data-model.md` §7; `physics/ball.rs` (`BallEnv`),
`live_match.rs`: `LiveMatch::new`, field `env`, reception code (grep `reception_probability`
and `bad_touch`), `dynamics/mod.rs` + `dynamics/model.rs` (`temperature_c`, `stakes`,
`apply_effective`, `sample_form`), `config/dynamics.rs`, `skills.rs`, `match_loop.rs` lines
that build `BallEnv` from `sandbox` (pattern only), `fsim-cli/src/main.rs` match command.

Design:
- `src/context.rs` (< 250 lines) `MatchContext { rain 0..1, wind_x_ms, wind_y_ms,
  temperature_c, pitch_quality 0..1, home: Option<u8> (team index), crowd_fill 0..1,
  stakes 0..1, referee: RefereeProfile { strictness 0..1, advantage_tendency 0..1,
  home_bias 0..1 } }`, plus pure functions turning it into model inputs (below).
- Config `config/context.json` + `config/context.rs` (`ContextConfig`: `default: MatchContext`
  fields and the effect coefficients; serde deny_unknown_fields, range checks; register in
  `Config` and `embedded.rs`). Defaults: rain 0, wind 0, temperature = the current
  `dynamics.default_temperature_c`, pitch_quality = value that maps to the current ball
  bounce (0.5), home none, crowd 0, stakes = current `dynamics.default_stakes`, referee
  0.5/0.5/0. Remove `default_temperature_c` and `default_stakes` from `dynamics.json` and
  `DynamicsConfig` only if no test reads them (grep found none); dynamics takes both from the
  context now.
- API: `LiveMatch::with_context(seed, cfg, teams, ctx, sink)`; `LiveMatch::new` calls it
  with `cfg.context.default`. `pub fn context(&self) -> &MatchContext`.
- Effects (coefficients in `context.json`, each zero-impact at the neutral default):
  1. Rain: multiplicative penalty on effective `control` and `long_pass` (and `cross`),
     applied where dynamics builds effective skills; ball rolling/bounce through
     `BallEnv.rain` (physics already has `rain_*_scale`).
  2. Wind: `BallEnv.wind` from the context (high balls drift).
  3. Temperature: passed to dynamics fatigue drain (already supported).
  4. Pitch quality: `BallEnv.pitch_bounce` from quality; first-touch noise: reception
     success probability reduced by `pitch_noise_gain * (1 - quality_norm)` (neutral at the
     default quality).
  5. Home/crowd: the home team starts with morale and confidence shifted by
     `home_morale_gain * crowd_fill` and `home_confidence_gain * crowd_fill` (total expected
     effect about +0.3-0.4 goals per spec: only the config knobs, do not calibrate).
  6. Stakes: into `sample_form` (already) and a `pressure` amplitude on confidence swings:
     confidence loss/gain multiplied by `1 + stakes_swing_gain * (stakes - stakes_ref)`
     scaled by (1 - pressure_handling).
  7. Referee profile: store only, expose via `context().referee`; used by m6-005. Add no
     behavior now.
- CLI `fsim match`: flags `--rain`, `--wind-x`, `--wind-y`, `--temp`, `--pitch-quality`,
  `--home` (A|B), `--crowd`, `--stakes`; unset flags keep config defaults. Keep existing
  flags/behavior unchanged.
- Pitch SIZE variation is NOT in scope (touches all geometry and the viewer).

Tests `tests/new_context.rs`:
1. Neutral default: `with_context(default)` and `new` give identical state hashes after
   2 minutes; golden hashes in `determinism.rs` stay unchanged (do NOT edit that file).
2. Rain: effective `control`, `long_pass`, `cross` strictly lower with rain 1.0 than with 0
   for the same squad; other skills unchanged.
3. Temperature 35 C: mean fatigue after 20 simulated minutes is higher than at 15 C (same
   seed).
4. Home: with `home = Some(0)` and `crowd = 1.0`, team 0 initial morale/confidence higher than
   team 1; with crowd 0 no difference.
5. Wind: a ball launched with wind_x = 8 m/s lands further downwind than with 0 (use
   `BallModel` directly like existing physics tests; or a 20-minute match asserting final
   states differ, whichever is robust).
6. Statistical, fixed seeds: over seeds 1..=6 x 15 simulated minutes, mean pass accuracy
   with rain 1.0 and pitch_quality 0.2 is lower than with defaults. Seeds are fixed, so this
   is deterministic; if it fails with your coefficients, adjust the coefficients in
   `context.json`, not the test.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; golden hashes unchanged
- default full-match time stays < 0.5 s

Out of scope: pitch size, referee behavior, calibrating effect sizes (M8), viewer controls
for context (M11).
