---
allow: crates/fsim-core/src/setpieces.rs, crates/fsim-core/src/setpieces/**, crates/fsim-core/src/aerial.rs, crates/fsim-core/src/aerial/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/positioning/team.rs, crates/fsim-core/src/skills.rs, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/setpieces.json, config/aerial.json, crates/fsim-cli/src/main.rs
---
# m6-006b: corners and aerial duels

Goal: corners are taken with real structure (layout, delivery choice, crowded box), and
high balls are contested in the air by height, jumping and heading skill, with crowd
blocking. Aerial duels apply to ALL lofted balls, corners just stress them. Spec:
`docs/06-match-rules.md` §2 ("Угловые", "Верховая борьба в толпе с блоками") and
`docs/03-decisions.md` §7 last bullet (read only those).

Requirements: REQ-M6-006

Read first (nothing else): `live_match.rs`: `resolve_contact` (reception: nearest player in
reach and `ball z <= reach_height`), `execute_pass`, `execute_shot`, `check_out_of_play`
(corner restart), `update_dead`, the first-decision restriction code added by m6-006a
(`IntentBonus.allowed_kinds`), stats; `setpieces.rs` + `setpieces/*` (m6-006a layouts and
`util.rs`), `config/setpieces.rs` (+ `config/setpieces.json`), `skills.rs` (`aerial` skill),
`positioning/team.rs` (`TeamSetup`; heights are not stored yet: `Squad.height_cm` exists in
`data.rs`, `TeamSetup::uniform` has none: use a configurable default), `rules.rs`
(`RestartKind::Corner`), `referee.rs` (fouls: optional push foul), styles params
(`directness`, `marking`, `counter_attack`, `final_third`).

Design:
1. Heights: add `height_m: [f32; STARTERS]` to `TeamSetup` filled from `Squad.height_cm` in
   `from_squad`; `uniform` uses `aerial.default_height_m`.
2. New module `src/aerial.rs` (+ `aerial/`), config `config/aerial.json` + `config/aerial.rs`
   (`AerialConfig`; register in `Config` + `embedded.rs`; range checks). Pure functions:
   - `header_reach_m(height_m, aerial_skill, cfg)` = `height_m + jump_gain_m * aerial_skill`
     (a player can play a ball whose z at contact <= reach and > the foot-level
     `control.reach_height_m`).
   - `contest_weights(contenders, ...)`: weight = exp(k_skill*aerial_skill + k_height*(reach -
     ref) + k_arrival*earlier_arrival_s - k_crowd*blockers_nearby + k_keeper*is_keeper);
     winner by sampling from `Stream::Duels` (deterministic, fixed arrays, no alloc);
     "blocking": each opponent within `block_radius_m` of a contender reduces that
     contender's weight (marking shield, config), and with probability `push_foul_p *
     (1 - ...)` the stronger attacker is flagged for a push (optional: only if calling a
     foul through `referee.rs` is cheap; otherwise skip and note it).
   - Keeper: in the penalty area, the keeper contests with `aerial_command`-like strength
     (use effective `aerial` skill times `keeper_reach_bonus`), reach from
     `shot.save.reach_height_m`, and CLAIMS (catch) with prob from `handling` skill
     (reuse `catch_share` logic from saves) or punches away.
3. Wiring: in `resolve_contact`, when the ball is airborne (`z > control.reach_height_m`),
   use `aerial::contenders` (every player within `header_radius_m` of the ball's position at
   the closest approach, whose reach covers the ball height) and resolve a duel; ground balls
   keep the existing path. Outcomes of the header winner:
   - Attacker near the opponent goal (within `header_shot_max_m`, config, and angle ok):
     header shot through the existing `execute_shot` physics/xG with `header_finish_penalty`
     (use `heading`-based accuracy: `skills.aerial` as a proxy) and lower power;
   - Otherwise a flick-on/knock-down toward the nearest teammate with the existing pass
     accuracy model; defenders: a clearance header away from goal toward the nearest
     touchline (reuse `Clearance` launch).
4. Corners (`RestartKind::Corner`): 
   - Layout in `setpieces/corner.rs` (pure, tested): taker at the corner arc; attackers in the
     box: `corner.attackers_base + round(style terms)` clamped to
     `[attackers_min, attackers_max]`, chosen by `(height_m, aerial)` highest first among
     non-keepers, placed at near post, 6-yard-line centre, penalty-spot area, far post and the
     edge of the box (one on the arc for cutbacks); rest-defense of `rest_defenders`
     (config) stays back (more when `counter_attack` is high is NOT a rule: derive from the
     style `counter_attack`/`directness` numeric terms). Defenders: zonal posts on the
     near and far post + 6-yard-line zone slots; the rest marking the attackers in the box
     with an assignment from nearest-by-distance weighted by `marking` (0 zone ... 1 man);
     keeper at 2-3 m from the goal line, central.
   - Delivery: the taker (not the nearest outfielder: choose the teammate with best
     `corners`-like skill = `cross` skill among those within `taker_search_m`) picks among
     `NearPost`, `FarPost`, `PenaltySpot` (11 m line), `Short` (pass to the short option),
     `Cutback` (edge of box). Score each zone by expected aerial advantage of the attackers
     there against nearest defenders + keeper reach, times delivery accuracy, with a softmax
     (`decisions` temperature as in `decide`); short corners get a bonus from `buildup_short`.
     Execute lofted balls through `execute_pass` (target = the zone point, `NO_SLOT`
     receiver; swing + height from the existing pass launch for `Kind::Long`), short corner
     as a normal `PassFeet`. The taker's accuracy uses `cross` skill.
   - After the ball is kicked, layouts release (reuse m6-006a hold logic).
5. Stats: `corners: [u32; 2]` (taken by), `corner_deliveries: [[u32; 5]; 2]` (by zone),
   `aerial_duels: [u32; 2]` (won by team), `header_shots: [u32; 2]`, `goals_from_corners:
   [u32; 2]` (a goal within `corner.goal_window_s` of the corner kick). `fsim match` prints
   `угловые A: N (ближняя X, дальняя Y, пенальти-спот Z, короткие S, откат C), верховые
   выиграно W, удары головой H, голов с углового G`.

Tests `tests/new_corners.rs` (pure ones first, they must not need a match):
1. `header_reach_m` monotonic in height and aerial skill; at skill 0 and default height the
   reach exceeds `control.reach_height_m` only for tall players (document the numbers).
2. `contest_weights`: a taller higher-skill player wins more often over 10,000 draws; adding
   blockers around a contender lowers its win rate; the keeper in his box wins more than a
   same-skill outfielder.
3. Corner layout: attackers in box in `[min, max]`; tallest forwards/centre-backs chosen;
   `rest_defenders` stay beyond the halfway-side limit; all positions in the pitch; defender
   count at the posts as configured.
4. Seeded full matches (seeds 1..=3): corners > 5 per match total; at least one aerial duel and
   one header shot per match; no panic; deterministic repeat.
5. `goals_from_corners / corners` <= 0.25 over the three seeds (sanity upper bound only;
   do not tune to hit a number).

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- full-match time < 0.5 s; seed-1 printed corner line in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: free kicks, walls, penalties (m6-006c), keeper positioning (m6-007), viewer
icons, calibration of corner/aerial rates (M8).
