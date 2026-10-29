---
allow: crates/fsim-core/src/dynamics/**, crates/fsim-core/src/dynamics.rs, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/skills.rs, crates/fsim-core/src/positioning/team.rs, crates/fsim-core/src/embedded.rs, crates/fsim-core/src/config/**, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/dynamics.json, crates/fsim-cli/src/main.rs
---
# m6-001: player dynamics (fatigue, confidence, morale, day form)

Goal: in `LiveMatch`, players tire, gain/lose confidence and morale, and each has a day form.
These modify effective skills, body speed/accel, concentration and the decision softmax
temperature. Spec: `docs/06-match-rules.md` §5 and `docs/01-data-model.md` §3 last paragraph,
§8 (read only those parts).

Requirements: REQ-M6-001

Read first (nothing else): `skills.rs` (`Skills`, `Mental`), `positioning/team.rs`
(`TeamSetup`: how `skills`, `mental`, `body`, `concentration`, `work_rate` are filled in
`from_squad` and `uniform`), `attrs.rs` (attribute names), `live_match.rs`: `LiveMatch::new`,
the tick body (grep `fn step`), the places that read `play.teams[..].skills[..]` /
`.mental[..]` / `.concentration[..]` (grep them), `decision/mod.rs` softmax block (config
`softmax.morale` / `softmax.fatigue` are currently constants), `physics/body.rs`
(`BodyParams`), `config/decision.rs` for config style, `embedded.rs` for how top-level
config files are bundled.

Design:
- New module `dynamics/` (files < 250 lines each: `mod.rs` state + update, `model.rs` pure
  formulas). New config file `config/dynamics.json` + `config/dynamics.rs` (serde,
  `deny_unknown_fields`, range checks), registered in `Config` loading and in `embedded.rs`
  (the existing test `embedded_files_match_config_directory` must pass).
- State (fixed arrays, SoA, no alloc): `fatigue[PLAYERS]` 0 fresh .. 1 exhausted,
  `confidence[PLAYERS]` 0..1 (start .5), `morale[2]` team 0..1 (start .5) plus per-player
  offset not needed, `form[PLAYERS]` multiplier ~1.
- Per-player extra attributes needed (stamina, natural_fitness, recovery, consistency,
  big_matches, pressure_handling, leadership): add a small `DynAttrs` array to `TeamSetup`
  (effective 0..1 after curves), filled in both constructors. Additive change only; tests
  construct `TeamSetup` via constructors, keep it that way.
- Fatigue: per tick `drain = base + k_speed*(v/vmax)^2 + k_sprint*[v > sprint_frac*vmax]`
  scaled by `(1 - a*stamina - b*natural_fitness)`, by temperature factor
  (`context.temperature_c` defaults to 15 in a `DynamicsConfig::default_temperature`
  until M6-003 supplies context) and by `1 + k_press*pressure` is OPTIONAL (skip if
  not cheap). `recover(seconds)` applies recovery in pauses (dead ball: slow, uses
  `recovery`; half-time hook for m6-002: a pub fn taking seconds).
  Physical modifier `phys_mult = 1 - max_drop * fatigue^shape` with `max_drop = 0.30`
  (spec: up to -30% by the end; config). It scales `body.max_speed`, `accel`
  (via recomputing `world.body[n]` from the base body kept in `TeamSetup`) and a smaller
  `tech_drop` on technical skills; concentration drops too.
- Confidence: +gain after good events, -loss after bad ones, amplitude scaled by
  `pressure_handling` (lower = bigger swings), decays toward .5 at `decay_per_s`.
  Events (hook functions called from `live_match.rs`, one line each): pass completed (+small),
  pass lost/intercepted (-), tackle won/lost, shot on target, goal scored (+big), goal
  conceded (-big for the conceding team; the keeper more), bad touch (-). Cards are not
  implemented yet: provide `on_card(team, slot)` but do not call it.
- Morale (team): +after own goal, -after conceded, `leadership` of the team (mean of top 3)
  smooths the drop: `drop *= 1 - k_lead*leadership`; decays to .5 slowly.
- Day form: rolled once at match start from `Stream::Init`: `form ~ N(1 + shift, sd)` with
  `sd = sd_base * (1 - k*consistency)`, shift from `big_matches * stakes_gain` (stakes = a
  `dynamics.default_stakes`, replaced by context in M6-003); clamp to `[form_min, form_max]`.
- Effective skills: keep base `Skills`/`Mental` in `TeamSetup`; `LiveMatch` owns
  `eff_skills: [[Skills; 11]; 2]`, `eff_mental`, `eff_concentration`, recomputed for a player
  once per game minute and immediately for the acting player on events (cheap: 13 mults).
  effective = base * form * conf_mult(confidence) * group modifiers. Replace the reads in
  `live_match.rs` (and anything it passes into `decision::Ctx`) with the effective ones.
  `Ctx.team` is `&TeamSetup`: since you must not change `Ctx`'s fields, write the effective
  values into a per-match clone of `TeamSetup` (`LiveMatch` already owns `play.teams`):
  update `self.play.teams[k].skills/mental/concentration/body` in place from the immutable
  base copy kept in `dynamics` state. That keeps every existing reader working unchanged.
- Decision temperature: feed `dynamics.morale` and mean fatigue of the carrier into
  `decide` instead of the constants: add them to `IntentBonus`-style extra param OR set
  `Mental`/team fields the softmax already reads; you may NOT add fields to `Ctx`. Simplest:
  extend `decide_with_intent`'s `IntentBonus` (it is ours) with `morale` and `fatigue`
  fields (default = current config constants for `decide`).
- Stats/CLI: `MatchStats` gets nothing; add to `fsim match` output one line per team
  `динамика A: усталость сред. X, мораль Y, уверенность Z` at the end of the match.

Tests `tests/new_dynamics.rs` (unit-level on the pure model + one match test):
1. Sprinting for 60 s drains more than walking; higher `stamina` drains less (same load).
2. `phys_mult(fatigue=1.0)` is in `[0.69, 0.71]`; `phys_mult(0) == 1`.
3. Conceding lowers morale; with high `leadership` the drop is smaller.
4. Confidence swing is larger for low `pressure_handling`.
5. Form: over 2000 samples mean in [0.99, 1.01]*(1+shift), sd ordering by consistency.
6. 90-minute seeded match: end-of-match mean fatigue of outfielders in [0.25, 0.9], last
   15 minutes mean sprint speed < first 15 minutes (measure from a few sampled ticks),
   identical results for two runs with the same seed.

Acceptance:
- `verify fast fsim-core`, then `verify full` pass (alloc test: no allocation in the tick)
- 90-min seed-1 time < 0.5 s (put number + printed dynamics line in handoff notes)
- Golden hashes updated once at the end

Out of scope: substitutes, half-time itself (m6-002 will call `recover`), context/weather
(m6-003), cards, calibration of coefficients (M8), viewer.
