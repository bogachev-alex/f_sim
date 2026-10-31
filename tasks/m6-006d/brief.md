---
allow: crates/fsim-core/src/setpieces.rs, crates/fsim-core/src/setpieces/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/skills.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/setpieces.json, config/composites.json, crates/fsim-cli/src/main.rs
---
# m6-006d: penalties and the foul-in-the-box rule

Goal: a called foul by a defender inside his own penalty area is a penalty kick, taken and
saved with a believable taker/keeper duel. Spec: `docs/06-match-rules.md` §2 ("пенальти") and
§1 (keeper save) (read only those).

Requirements: REQ-M6-006

Read first (nothing else): `live_match.rs`: `stop_for_foul` (has the `// m6-006:` marker),
`commit_foul`, `call_pending`, `start_dead`, `update_dead`, the m6-006a/c restart code
(layout hook in the tick body, first-decision restriction `IntentBonus.allowed_kinds`),
`execute_shot_mode`, `resolve_save`, `resolve_contact` (keeper reach), `MatchStats`,
`check_out_of_play`/goal handling (a penalty goal must score through the normal path);
`setpieces.rs` + `setpieces/free_kick.rs` (taker choice, layout helpers) +
`setpieces/util.rs`; `skills.rs`, `config/composites.json`, `config/setpieces.rs`.

Design:
1. Skill: add composite `penalty` = penalties .60, composure .25, technique .15 to
   `config/composites.json` and a `penalty` field to `Skills` (same treatment as
   `free_kick`).
2. Box rule: pure `setpieces::in_penalty_area(point_world, defending_team, pitch)` using the
   existing area constants. In `stop_for_foul` (called fouls only): if the foul spot is inside
   the DEFENDING (fouling) team's penalty area, award a penalty instead of the direct free
   kick. A foul in the box gets NO advantage window (referee stops play at once); attackers
   fouling in the opponent's box are ordinary free kicks as before. Remove the marker.
3. `RestartKind::Penalty` (add to the enum in `rules.rs`; update `restart_index`). Ball on the
   penalty mark: `x = ±(half_length - penalty_mark_m)` (real 11.0 m, named const), `y = 0`.
4. Layout (`setpieces/penalty.rs`, pure, tested, < 250 lines): taker = best `penalty` skill
   among outfielders (nearest outfielder only if none better within the whole team? no: any
   outfielder of the team, config-free); keeper on the goal line centre; all other 18 players
   stand outside the penalty area AND at least 9.15 m from the mark (behind the arc), spread
   along the arc/edge (attackers and defenders alternating, deterministic by slot); players
   are held until the kick (layout released at the kick, then they sprint in for rebounds,
   no encroachment modeling).
5. Taking the kick: after the taker has the ball, first decision is forced to `Shot` only
   (`allowed_kinds` = Shot) and executed by `execute_shot_mode` with a penalty mode:
   skill = `penalty` skill (effective: includes confidence/form/fatigue), aim corner choice:
   left/right, low or high (config probabilities + skill-dependent accuracy), run-up power
   from skill; angle sigma smaller than open play (`penalty.angle_sigma_*`, config); composure
   under stakes matters through the effective skill only.
6. Keeper: at the kick the keeper picks a side `Left | Right | Centre` (`Stream::Duels`):
   `p_correct = clamp(0.5 + gain * (gk_shot_stop - penalty skill), p_min, p_max)` toward the
   true aim side, otherwise wrong side or centre stay (config); then he dives: set his
   target to the dive point (`dive_m` along the goal line, config) and sprint
   (`urgent`) with reaction delay `gk_reaction_s`; saving uses the existing contact/save
   physics (`resolve_save`) so reach and timing emerge. Misses (wide/over) and posts come
   from the shot error. After a save/parry the ball is live (rebound play).
7. Stats: `penalties: [u32; 2]` (awarded to), `penalty_goals: [u32; 2]`, `penalty_saved:
   [u32; 2]` (by the defending keeper's team index), `penalty_missed: [u32; 2]` (off target /
   post). `fsim match` prints `пенальти A: назначено N (голов G, сейвов S, мимо M)`.
8. Test hook: `#[doc(hidden)] pub fn debug_award_penalty(&mut self, team: usize, taker:
   Option<usize>)` that puts the match straight into the penalty procedure.

Tests `tests/new_penalties.rs`:
1. Pure `in_penalty_area` for both teams and pitch ends (inside, on the line, just outside).
2. Pure layout: ball on the mark, keeper centred on the line, the other 18 outside the area
   and >= 9.15 m from the mark; taker is the best `penalty` skill.
3. Pure keeper-side probability: monotone in `gk_shot_stop - penalty` and clamped.
4. 100 forced penalties on 100 seeds (new match per seed; use the hook; step until the
   penalty resolves, cap ticks): conversion between 0.60 and 0.92; a squad with higher taker
   skill converts more than one with lower skill (same seeds); a better keeper saves more.
5. Box rule: a seeded full match where `stop_for_foul` triggers in the box gives
   `restart_kind() == Penalty` with the ball on the mark; fouls outside the box remain
   DirectFreeKick (use `last_foul` / stats). Seeds 1..=6: at least 2 penalties awarded in total;
   no panic; deterministic repeat.
6. A penalty goal increments goals once and the match restarts with a kick-off by the other
   team (existing goal path).

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- full-match time < 0.5 s; seed-1 printed penalty lines in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: penalty shoot-outs, encroachment, handball, red cards for denying a goal-scoring
opportunity, keeper positioning (m6-007), viewer, calibration (M8).
