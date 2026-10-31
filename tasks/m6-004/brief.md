---
allow: crates/fsim-core/src/rules.rs, crates/fsim-core/src/rules/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/rules.json, crates/fsim-cli/src/main.rs
---
# m6-004: offside

Goal: the offside rule is applied at the moment of the pass (with a small referee error),
the restart is an indirect free kick for the defenders, and carriers know the rule. Spec:
`docs/06-match-rules.md` §3 bullet "Офсайд" (read only that).

Requirements: REQ-M6-004

Read first (nothing else): `live_match.rs`: `execute_pass`, `resolve_contact` (reception),
`start_dead`/`update_dead`/`acquire`, `MatchStats`, how `world.teams[k].offside_x` is used;
`decision/eval.rs`: `evaluate_pass`, `decision/mod.rs` `Ctx` (do not add fields: it is built
with literals in read-only tests), `config/decision.rs` for config style, `rng.rs`
(`Stream::Referee` exists, use it), `embedded.rs`.

Rules (implement exactly):
- Offside line for team k at pass time (team coordinates, X toward the opponent goal):
  `line = max(second-last opponent x INCLUDING the goalkeeper, ball x, halfway x)`.
  A teammate (not the passer) is in an offside position if `x > line + margin_m`.
- Judged at the moment the pass is launched, using positions with a referee measurement
  error: each candidate's x gets `Normal(0, error_m)` noise from `Stream::Referee`
  (only draw for players who are within 3 * error_m of the line, to keep RNG use small).
  Store a bitmask `offside_mask` and the positions of flagged players at launch (fixed
  arrays on `LiveMatch`).
- The offence is committed when the FIRST contact with the ball after that pass is by a
  flagged teammate. If an opponent touches it first (interception, save, block) or the ball
  leaves play, no offence. Clear the mask on any other state change.
- Exemptions: a pass taken directly from a dead-ball restart (kick-off, goal kick, throw-in,
  corner; for now any pass that is the first one after `update_dead` handed the ball to the
  taker) is never offside; a pass played backward from the passer's own half is irrelevant
  because the line includes the halfway; a player in his own half is never offside.
- Punishment: restart for the opponents as an indirect free kick: use the existing
  dead-ball mechanism (`start_dead`) at the flagged player's position at pass time (taker =
  nearest outfield opponent, wait = `restart.dead_s`). Introduce
  `enum RestartKind { Kickoff, GoalKick, ThrowIn, Corner, IndirectFreeKick }` in
  `rules.rs`, store the current kind on `LiveMatch` (`pub fn restart_kind()`), and set it in
  all existing restarts (m6-006 will extend). Do not change restart behavior otherwise.
- Stats: `MatchStats.offsides: [u32; 2]` (offences committed by team). A
  `pub last_offside: Option<OffsideEvent { tick, team, slot, pos, line }>` for tests/debug.
- Carrier knowledge: in `decision/eval.rs::evaluate_pass`, for pass candidates with a
  receiver (`c.slot != NO_SLOT`) compute `p_flag` = probability the receiver is flagged
  now: `sigmoid((receiver_x_now - line - margin) / error_m_scale)` with the line computed
  from `ctx.opp_pos` and `ctx.mates_pos[ctx.me]` (passer x ~ ball x) with the same formula
  (shared pure function from `rules.rs`, used by both sides), exempting restart passes
  is not possible in Ctx: ignore the exemption in the estimate. Then
  `c.p *= (1 - p_flag)`. This is applied BEFORE `u` is computed. Do not change stage 1.
  (Result: through balls to a player who is already offside are rejected; runs must time
  their start, which m5-004 already does.)
- Offside trap / line stepping: out of scope.
- Config `config/rules.json` + `config/rules.rs` (`RulesConfig`, section `offside`:
  `enabled` (bool), `margin_m` (default 0.0), `error_m` (default 0.3), `flag_scale_m`
  (default 0.5); range checks; register in `Config` and `embedded.rs`). Every number in config.

Tests `tests/new_offside.rs`:
1. Pure: line = max(second-last incl. GK, ball, halfway) for several arrangements; flagged
   iff beyond line + margin; own-half player never flagged.
2. Pure: `p_flag` monotonic in distance beyond the line and ~0.5 at the line.
3. Decision (like `new_lookahead.rs`): a pass to a teammate 3 m beyond the line has lower
   utility `u` than the same pass geometry with the teammate 1 m behind the line.
4. Seeded matches (seeds 1..=3, full 90 min): `offsides` total > 0 for at least one team in
   every seed, and each team's count < 60 per match; after each offence the next state is a
   Dead restart for the OTHER team with `restart_kind() == IndirectFreeKick`
   (use `last_offside` and step until the state changes), and the restart point equals
   `last_offside.pos`.
5. `enabled = false` in a cloned config gives zero offences.
6. Determinism: two runs with the same seed give identical stats.

Acceptance:
- `verify fast fsim-core`, `verify full` pass
- full-match time < 0.5 s; put `offsides` per team for seed 1 in handoff notes
- Golden hashes will change (behavior change): update once at the end, say so in notes

Out of scope: offside trap, interfering-without-touch, set-piece details (m6-006), referee
fouls (m6-005), viewer flags.
