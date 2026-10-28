---
allow: crates/fsim-core/src/intent.rs, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/*.json
---
# m5-003: team intent

Goal: every 1-2 s each team picks an intent from style, ball position, score and the
opponent's weak zone. Attacking intents add utility bonuses to the carrier's candidates;
an intent change forces an immediate re-decision. Spec: `docs/03-decisions.md` §5 (read only
that section) and `docs/05-styles.md` §1 (style parameter names).

Requirements: REQ-M5-004

Read first (nothing else): `decision/mod.rs` (`decide`, `Ctx`, `Candidate`),
`decision/eval.rs` (`style_bonus`, how `u` is built), `live_match.rs`: `maybe_decide`,
`next_decision`, owner/phase handling (grep `update_phase`), `team_play.rs`: `TeamPlay::plan`
only to see what team state exists, `config/decision.rs` for config style.

Constraints (important):
- `Ctx` is built with struct literals in read-only tests (`tests/models.rs`,
  `tests/new_lookahead.rs`): do NOT add fields to `Ctx` or change `decide`'s signature.
  Add `decide_with_intent(ctx, bonus: &IntentBonus, rng, commit, tick, hz)`; `decide` stays as
  a wrapper passing `IntentBonus::NEUTRAL`. `live_match` calls the new one.
- No new `Stream` variants and no RNG in intent selection: it is a deterministic function of
  state with hysteresis (`commit_margin`, min hold `min_hold_s`).
- Do not use `control_grid` (it is disabled by default). Weak zone: for the left / centre /
  right channels (thirds of pitch width) in the final third, score =
  xT(channel centre) * (1 - defender presence), presence from opponents inside the channel
  with 1/(1+dist) weights. Pick the channel with the highest score.

Change:
1. `src/intent.rs` (< 250 lines): `enum Attack { ProgressLeft, ProgressCentre, ProgressRight,
   SwitchPlay, Recycle, FastBreak, Overload }`, `enum Defence { Press, HoldBlock, ShiftToFlank,
   TouchlineTrap, Retreat }`, `struct TeamIntent { attack: Attack, defence: Defence,
   since_tick: u32, changed: bool }`, `fn update(...)` choosing from: style params
   (`directness`, `patience`, `tempo`, `overload_side`, `press_intensity`, `block_height`,
   `counter_attack`), ball x/y in team coordinates, score difference and minute, weak channel.
   Intent is re-evaluated every `period_s` (config, 1.5 default; 1.0..2.0) and held at least
   `min_hold_s`.
2. `IntentBonus` (Copy, no heap): per-candidate additive utility computed by
   `fn bonus(&self, kind, from, to) -> f32`: e.g. ProgressX rewards forward passes/carries whose
   target lies in that channel; SwitchPlay rewards lateral long passes crossing the width
   midline; Recycle rewards safe backward/lateral passes; FastBreak rewards forward distance;
   Overload rewards targets in the overload channel. Magnitudes in config (`intent.*_gain`).
   Apply inside `decide_with_intent` after stage-2 evaluation (like lookahead) for every
   candidate, so it affects the softmax.
3. In `live_match`, own `[TeamIntent; 2]`; update in the tick loop (not per tick: only when
   due); on `changed` set `self.next_decision = self.world.tick` for the carrier's team so the
   re-decision happens now. Expose `pub fn intent(&self, team) -> &TeamIntent` and
   count changes in `MatchStats` (`intent_changes: [u32; 2]`), printed by `fsim match` is NOT
   required.
4. Config section `intent` in `config/decision.json` (struct + range checks): `period_s`,
   `min_hold_s`, `commit_margin`, gains, score/minute thresholds. No magic numbers in code.
5. Golden hashes will change; update them once at the end.
6. `tests/new_intent.rs`: (a) with equal inputs `update` is deterministic and respects
   `min_hold_s` (no change before it elapses); (b) weak-channel choice: place opponents
   densely in the left channel, the chosen progression channel is not left; (c) 20-minute
   seeded match: `intent_changes` per team is between 1 per 3 s of play and 1 per 0.5 s
   (i.e. no dithering), and `fsim match` hash is stable across two runs.

Acceptance:
- `verify fast fsim-core`, then `verify full` pass
- 90-min seed-1 match time stays < 0.5 s (put the number and `intent_changes` in handoff notes)

Out of scope: defensive intent effects on positioning/pressing (only choose and store them),
off-ball runs (m5-004), viewer (m5-005), calibration.
