---
allow: crates/fsim-core/src/keeper.rs, crates/fsim-core/src/keeper/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/skills.rs, crates/fsim-core/src/positioning/**, crates/fsim-core/src/decision/**, crates/fsim-core/src/aerial.rs, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/keeper.json, config/composites.json, config/positioning.json, crates/fsim-cli/src/main.rs
---
# m6-007: goalkeeper (positioning, rush-out, crosses, distribution)

Goal: the keeper behaves like a keeper: stands on the ball-posts bisector, comes out for
through balls and 1v1s, claims or punches crosses, and distributes short or long by style and
pressure. Spec: `docs/06-match-rules.md` §1 (read only that).

Requirements: REQ-M6-007

Read first (nothing else): `positioning/anchors.rs` (keeper branch of `compute`, uses
`cfg.keeper`), `config/positioning.json` `keeper`, `live_match.rs`: `goalkeeper_reaction`,
`assign_chasers`, `predict_ball`, `keeper_claim`, `resolve_save`, `resolve_contact` (keeper
reach), the goal-kick restart code (`setpieces/goal_kick.rs`, `IntentBonus.max_pass_m` /
`allowed_kinds` use), `aerial.rs` (`keeper_reach_m`, `claim_probability`);
`decision/candidates.rs` keeper pass handling; `skills.rs`, `config/composites.json`,
`config/aerial.json`, `embedded.rs`, `config/mod.rs` (how a top-level config is registered).

Design:
1. Skills: composites `gk_command` = aerial_command .60, handling .20, gk_positioning .20;
   `gk_rush` = rushing_out .45, one_on_ones .35, reflexes .20; `gk_distribution` =
   kicking .45, throwing .25, passing .30. Add fields to `Skills` like `penalty`.
2. New config `config/keeper.json` + `config/keeper.rs` (serde `deny_unknown_fields`, range
   checks), registered in `Config` and `embedded.rs`. All numbers below live there. Do not
   change existing `positioning.keeper` values unless the bisector replaces them (then remove
   the replaced keys and keep ranges consistent).
3. Bisector positioning (`keeper/position.rs`, pure, tested): keeper anchor lies on the
   bisector of the angle ball-left post / ball-right post, at depth `d` from the goal line:
   `d = clamp(lerp(depth_min, depth_max, threat) * (1 + sweeper_gain * line_height) * (1 +
   skill_gain * (gk_positioning - 0.5)), depth_min, depth_max)` where `threat` falls with ball
   distance to goal (0 beyond `threat_range_m`, 1 at the 6-yard line); a sweeper stands higher
   behind a high line (style `line_height`). Lateral position follows the bisector, capped so
   the keeper stays inside the posts +- margin. Replaces the `lateral_k * ball.y` rule for the
   keeper slot only; outfield anchors untouched. Keeper must still move at keeper speed (no
   teleport).
4. Rush-out (`keeper/rush.rs`, pure decision + small hook in the tick): evaluate every few
   ticks (config `eval_period_s`) while the opponent has or runs onto a through ball in the
   keeper's half. Rush when `t_gk < t_att - margin` using the arrival model for both (reuse
   the same arrival helper as defense), the ball is loose or moving toward goal and no
   defender is closer, and a Bernoulli on `gk_rush` (`Stream::Duels`) passes. 1v1 duel when
   the attacker is in possession inside `one_on_one_range_m` and goal-side of all defenders:
   the keeper closes down toward the ball-goal line; the attacker's shot error widens with
   closing speed (reuse shot mode's `angle_sigma`, add `rush.sigma_gain`) and the keeper
   wins the ball by a tackle-like dive roll weighted by `one_on_ones`. The keeper may
   handle the ball only inside his own penalty area (outside: treat as a normal
   defender, no hands; handball is out of scope, so simply forbid the claim outside).
5. Crosses (`keeper/cross.rs`): for lofted balls whose landing point is inside the keeper's
   area (from `predict_ball`): the keeper commits (anchor to landing point, `urgent`) if
   `t_gk + commit_margin_s < t_head` of the nearest header and `gk_command` roll passes;
   otherwise stays on the line. On arrival the existing contest/claim code decides (claim
   probability from `gk_command` instead of `gk_shot_stop`; punch direction away from goal and
   toward the nearer touchline). Corners keep their existing aerial contest; keeper
   participation should now use the new commit rule.
6. Distribution: when the keeper holds the ball (claim, save catch, back pass) he waits
   `hold_s..hold_max_s` (pressure shortens it) then decides: throw (<= `throw_max_m`, accuracy
   from `throwing`), short pass, or long kick (accuracy from `kicking`, error sigma from
   `gk_distribution`). Choice weights from style: `directness` and `build_up` raise long,
   `pass_to_keeper` / short-play styles raise short; nearby opponents (pressure within
   `press_radius_m`) push to long or clearance, empty zone pushes short. Goal kicks use the
   same weights (this is the known-issues item "goal kicks nearly all short": the observed
   share of long goal kicks across styles must spread, e.g. 10-60% depending on style).
   Implement through `IntentBonus` (kind mask and `max_pass_m`, no new `Ctx` fields).
7. Stats: `keeper_rushes: [u32;2]`, `keeper_rush_wins: [u32;2]` (ball won or shot
   disrupted), `keeper_claims: [u32;2]`, `keeper_punches: [u32;2]`, `keeper_throws`,
   `keeper_short`, `keeper_long: [u32;2]`. `fsim match` prints one `вратарь A: выходов R
   (успешно W), ловля C, кулаком P, ввод: руки T / низом S / дальний L` line per team.
8. Test hooks (`#[doc(hidden)] pub fn`): `debug_place_ball(pos, vel)`, `debug_keeper_pos(team)`
   if not already available; reuse existing ones.

Tests `tests/new_keeper.rs` (plus pure unit tests in the new modules):
1. Pure bisector: central ball -> keeper on the x axis; ball at the touchline -> offset toward
   the near post but inside the posts + margin; depth grows with threat and `line_height`;
   deterministic.
2. Pure rush decision: monotone in `t_att - t_gk`; never rush when a defender is closer.
3. Simulated: ball placed 25 m out in the middle, no attackers near -> keeper position over
   a few seconds sits within 0.5 m of the bisector point (ticks after he arrives).
4. Simulated: through ball with attacker near the edge of the area -> keeper rushes out and
   in 100 seeds wins/disrupts between 25% and 80% of 1v1s; a keeper with higher `gk_rush` wins
   more than one with lower (same seeds).
5. Simulated crosses: 100 seeded crosses into the 6-yard box: better `gk_command` claims or
   punches more crosses; claims never happen outside the area.
6. Distribution: across seeds 1..=4 and the three most different styles, the long share of
   goal kicks differs by at least 0.15 between the most direct and the most patient style;
   no panic; deterministic repeat.
7. A full match, seeds 1..=3: no keeper outside own area when holding the ball; alloc test
   passes; native hash repeat equal.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- full-match time < 0.5 s; seed-1 printed keeper lines in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: keepers sent off, handball, viewer, calibration (M8), shoot-outs, new `Stream`
variants, new `Ctx` fields, refactoring `live_match.rs` beyond the hooks (put new logic into
`keeper/*.rs`, each file < 250 lines).
