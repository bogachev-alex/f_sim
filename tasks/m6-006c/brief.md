---
allow: crates/fsim-core/src/setpieces.rs, crates/fsim-core/src/setpieces/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/skills.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/setpieces.json, config/composites.json, crates/fsim-cli/src/main.rs
---
# m6-006c: direct and indirect free kicks, wall

Goal: free kicks (after called fouls: direct; after offside: indirect) are set pieces with
a taker choice, a wall, a keeper and a box crowd, and the taker chooses between shooting
over/around the wall and delivering. Penalties and the foul-in-the-box rule are the next
task (m6-006d): until then fouls inside the box stay plain direct free kicks (keep the
`// m6-006:` marker). Spec: `docs/06-match-rules.md` §2 ("штрафные (прямые и непрямые,
стенка)") (read only that).

Requirements: REQ-M6-006

Read first (nothing else): `live_match.rs`: `stop_for_foul`, `commit_offside`, `start_dead`,
`update_dead`, the m6-006a/b restart code (layout hook in the tick body, first-decision
restriction with `IntentBonus.allowed_kinds` / `max_pass_m`, corner taker choice),
`execute_shot_mode`, shot-block code in `resolve_contact`; `setpieces.rs` + `setpieces/corner.rs`
(marking/box-crowd helpers to reuse) + `setpieces/util.rs`; `decision/eval.rs`
`evaluate_shot`, `decision/shot.rs`, `decision/intent.rs` (`IntentBonus`); `skills.rs` +
`config/composites.json` (add composite `free_kick`), `config/setpieces.rs` (+json).

Design:
1. Skill: add composite `free_kick` = free_kicks .60, technique .25, composure .15 to
   `config/composites.json` and a `free_kick` field to `Skills` (`from_attrs`, effective
   modifiers like the other technical skills). No test constructs `Skills` with a literal.
2. `setpieces/free_kick.rs` (pure, tested; < 250 lines; split into a second file if needed):
   - Taker: the outfielder with the highest `free_kick` skill within `taker_search_m` of the
     ball (config); fallback nearest outfielder.
   - Wall size from the distance to the goal centre via a config table (e.g. `[{max_m, n}]`:
     within 16 m 5, 22 m 4, 28 m 3, 35 m 2, beyond 0; also 0 when the ball is closer to the
     goal line than the penalty box limit for indirect cases in the box: use 5 there). Wall
     players = the tallest outfield defenders (use `height_m`) with a bias to those closest
     to the spot; placed `wall_distance_m` (real const 9.15 m) from the ball on the line to
     the goal centre, shoulder-to-shoulder (`wall_spacing_m`), shifted toward the near post
     by `wall_shift_m`. No attacker within 9.15 m of the ball except the taker/dummy.
   - Keeper: positioned on the far side of the wall's cover (central + toward the far post
     by `keeper_shift_m`), depth by `gk_positioning` is NOT required here.
   - Attackers: a crowd in/around the box for crosses, 1 "dummy" shooter beside the taker for
     direct kicks, rest defenders back as in corners (reuse the corner helpers). Other
     defenders mark the attackers' crowd (`marking` weighted as in corners).
3. Decision at the free kick (use the first-decision restriction):
   - DirectFreeKick: allowed `Shot` (only when distance <= `fk.shot_max_m`), `PassFeet`,
     `PassSpace`, `Long` (a cross/lofted delivery); no Dribble/Shield/Through/Clearance.
   - IndirectFreeKick: same but NO `Shot` (indirect: must touch another player first;
     a dummy pass then shot is natural game flow).
   - Extend `IntentBonus` with `shot_scale: f32` (default 1.0) multiplying the success
     probability of Shot candidates; set it from the wall: `1 - wall_block_probability`
     where the probability is the angular fraction of the goal mouth hidden behind the wall,
     reduced by a `loft_over_wall` factor for skilled takers. Do NOT add fields to `Ctx`.
4. Execution: free-kick shots go through `execute_shot_mode` with a new `free_kick: bool`
   (or `ShotMode` enum) argument: skill = `free_kick` skill, aims a bit above the wall top
   over the wall (`fk.loft_margin_m`) with extra vertical error sigma (`fk.vertical_sigma`
   scaled by skill) so poor takers hit the wall; the existing field-player block code
   handles the wall (wall players must not "jump"; they are static obstacles; the wall
   breaks up when the ball is kicked: layout released immediately like in m6-006a/b).
   Long deliveries are lofted passes to the box with the same zone logic as corners where
   sensible (reuse `choose_delivery`/zone points if it fits, or the normal candidate set).
5. Stats: `free_kicks: [[u32; 2]; 2]` (index 0 direct / 1 indirect, by team taking it),
   `fk_shots: [u32; 2]`, `fk_goals: [u32; 2]`, `wall_blocks: [u32; 2]` (a shot from a free
   kick blocked by a wall player, counted for the team defending). `fsim match` prints
   `штрафные A: прямых D (ударов S, голов G), непрямых I`.

Tests `tests/new_free_kicks.rs` (pure first):
1. Wall size table: distances map to the configured counts; zero beyond the last threshold.
2. Wall geometry: wall players lie on the line ball -> goal centre at `wall_distance_m`
   (tolerance 0.5 m), spaced as configured, no attacker within 9.15 m of the ball except the
   taker and dummy; all positions inside the pitch.
3. Taker choice: the player with the highest `free_kick` skill within range is chosen.
4. `shot_scale`: a Shot candidate's utility is lower with a full wall than without (like
   `new_lookahead.rs` decision test); for IndirectFreeKick a Shot is never chosen over 200 seeds.
5. Seeded full matches (seeds 1..=3): at least 5 direct free kicks per match in total and at
   least one free-kick shot; `fk_goals / fk_shots` <= 0.35 (sanity bound; do not tune to a
   number); no panic; deterministic repeat.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- full-match time < 0.5 s; seed-1 printed free-kick lines in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: penalties and the foul-in-the-box rule (m6-006d), keeper positioning logic
(m6-007), viewer, calibration of free-kick frequencies and conversion (M8).
