---
allow: crates/fsim-core/src/coach.rs, crates/fsim-core/src/coach/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/live_match/**, crates/fsim-core/src/positioning/team.rs, crates/fsim-core/src/dynamics/**, crates/fsim-core/src/skills.rs, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, config/coach.json, crates/fsim-cli/src/main.rs
---
# m6-008: coach AI (substitutions, style shifts, half-time analysis)

Goal: an optional in-match coach that substitutes tired / carded / tactically needed players,
shifts style by the score late in the game and adjusts style at half-time from match metrics.
It is OFF by default, so default matches and ALL golden hashes stay unchanged.
Spec: `docs/06-match-rules.md` §4 (read only that).

Requirements: REQ-M6-008

Read first (nothing else): `positioning/team.rs` (`from_squad` takes only the first 11
players: the rest are the bench; `build`, derived per-slot arrays, `Style`), `fsim-gen`
squad shape (`Squad.players`: 11 starters then bench), `dynamics/mod.rs` (per-player state,
`apply_effective`, `refresh_player`, `on_card`, `mean_outfield_fatigue`), `live_match.rs`
root (`LiveMatch::new/with_context/run_full`, `MatchStats`), `live_match/clock_flow.rs`
(phases, half-time hook), `live_match/referee_flow.rs` (cards, sent-off sentinel, which
players are yellow-carded), `live_match/restarts.rs` (dead-ball entry points),
`context.rs`, `config/mod.rs` + `embedded.rs` (register a new top-level config).

Design:
1. Config `config/coach.json` + `config/coach.rs` (serde `deny_unknown_fields`, range checks,
   registered in `Config` and `embedded.rs`): `max_subs` 5, `max_windows` 3 (halftime counts
   as free window), `min_gap_s`, `eval_period_s`, fatigue sub threshold, `min_minute`
   (55 for fatigue), yellow-defender rule minute (60) and risk threshold, score rules
   (`trail_minute` 60, `lead_minute` 70, goal difference triggers), style shift deltas and
   caps (`max_shift` per parameter relative to the base style), half-time analysis
   thresholds. Every number in this file, none in code.
2. Bench: `TeamSetup` gains `bench: Vec<BenchPlayer>` (empty for `uniform`, so no subs
   there). `BenchPlayer` holds the same derived per-player values as one slot (skills, body,
   mental, dyn_attrs, height, temperament, concentration, work_rate, off_the_ball, teamwork,
   run_bias, plus position). Build them in `from_squad` with the SAME per-player derivation
   as the starters (extract a per-player function from `build` if needed; that extraction
   must not change any starter value or hash). Squads with fewer than 12 players have an
   empty bench.
3. Pure decision module `coach/` (each file < 250 lines, all pure and unit tested):
   - `subs.rs`: `choose(view: &CoachView, cfg) -> Option<Sub{slot, bench_idx}>` where the
     view has minute, score diff, per-slot fatigue/yellow/sent-off/position group, bench
     positions, subs used. Rules in priority order: (a) fatigue: the most tired outfielder
     above threshold after `min_minute`, replaced by the best same-group bench player;
     (b) yellow-carded defender after minute 60 when the team trails or the opposing
     attack is strong (config risk), replaced by a defender; (c) trailing after
     `trail_minute`: swap the weakest-attack-skill defender/midfielder for a forward;
     (d) leading by >= 1 after `lead_minute`: swap a forward for a defender/midfielder.
     Never the keeper, never a sent-off player, never exceeds `max_subs`/`max_windows`/
     `min_gap_s`, deterministic tie-break by slot index.
   - `style.rs`: `score_shift(minute, diff, base, cfg) -> StyleDelta`: leading after
     `lead_minute`: lower `block_height`/`line_height`, lower `tempo`; trailing: raise
     `directness`, `width_in`/width, `press_intensity`; clamped to `max_shift` of the base
     style, linear ramp (no step jumps), zero before the minute.
   - `halftime.rs`: `analyze(stats_for_team, cfg) -> StyleDelta` from the match metrics
     already in `MatchStats`: (a) opponent attacks / shots concentrated on one flank
     (share > threshold) -> raise `compactness` by `step`; (b) our pressing yields too few
     ball wins per opponent pass in their half (use existing counters; if none exists use
     tackles won + interceptions in the opposing half per opponent pass) -> lower
     `press_intensity` by `step`, otherwise keep; (c) own possession high but few shots ->
     raise `directness` by `step`. All steps and thresholds in config, all clamped.
4. Engine wiring (`live_match/coach_flow.rs`, new, < 250 lines): `LiveMatch::with_coach(...)`
   builder (or a field in a new `CoachMode` enum `Off | On` passed through a setter
   `set_coach(CoachMode)`; default `Off` for `new` and `with_context`). When `On`:
   - substitutions happen only at a dead ball (right after the restart is set up) or at
     half-time, never mid-play; evaluated every `eval_period_s` (and once at half-time);
     the new player takes over the slot (same role/position shape, bench player's skills and
     derived values), starts with fresh fatigue (reuse `refresh_player`/dynamics reset for
     the slot), neutral confidence, no cards; the sent-off player stays removed; the leaving
     player is parked off-pitch conceptually (his slot is overwritten; no extra body).
     Mid-match writes to `TeamSetup` clones must follow the existing "effective skills
     written into per-match TeamSetup clone" pattern; keep the tick loop allocation-free.
   - style shift is applied through `play.teams[k].style` every `eval_period_s` after the
     minute threshold (shift relative to the BASE style kept at match start; never
     accumulate); half-time analysis applies once at the break and stays for the second half.
   - everything deterministic, no RNG consumption (coach is a pure function of the state),
     so seeds with the coach OFF are bit-identical to today.
5. Stats/log: `MatchStats.subs: [Vec<..>]` is NOT allowed in the hot path; use fixed arrays:
   `subs: [u8;2]`, `sub_log: [[(u16 minute, u8 slot, u8 bench_idx); 5]; 2]`,
   `style_shifts: [u32;2]`, `halftime_applied: [bool;2]`. CLI `fsim match --coach` turns
   it on (default off) and prints `замены A: N (минута/слот ...)`, `тренер A: сдвиг стиля N раз`.
   `fsim-analysis` matchup code keeps the default (Off): add a one-line comment, no change.
6. Squads with a bench for tests: build one in the test from `fsim-gen` (check how other
   tests/CLI get squads; if the generator needs a seed use fixed ones).

Tests `tests/new_coach.rs` plus unit tests in the pure modules:
1. Pure `subs::choose`: fatigue rule picks the most tired outfielder only after
   `min_minute` and a same-group replacement; never the keeper or a sent-off player; respects
   `max_subs`; trailing/leading rules pick the described groups; deterministic.
2. Pure `style::score_shift`: zero before the minute, monotone ramp, clamped to `max_shift`,
   opposite directions for leading vs trailing.
3. Pure `halftime::analyze`: each of the three rules triggers on a crafted stats struct and
   not on a neutral one; clamped.
4. Coach OFF: a seeded full match with a squad that has a bench gives exactly the same
   `state_hash` as the same match built without a bench (bench unused), and the existing
   golden hashes are unchanged (do not edit `determinism.rs`).
5. Coach ON, seeds 1..=4 with generated squads: total subs per team between 1 and 5, never
   more than 5; at most `max_windows` windows; each sub happens at a dead ball or half-time
   (check the restart/phase state in the sub log hook); no sent-off player returns; the team
   has exactly 11 non-parked players after every sub; deterministic repeat (same hash).
6. Coach ON, a trailing team gets a forward-for-defender sub after minute 60 and its
   `directness` (read the live style) rises above base; a leading team gets the opposite.
   Use `debug` hooks for score / minute if needed (`#[doc(hidden)]` in `live_match/debug.rs`).
7. Alloc test (`tests/alloc.rs`) still green; full match with coach ON < 0.5 s.

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes
- ALL golden hashes unchanged (coach default Off); say so in the handoff
- seed-1 `fsim match --seed 1 --coach` printed coach lines in the handoff notes
- no config value outside `config/coach.json` besides pure named consts with doc comments

Out of scope: keeper substitutions, injuries, tactical formation changes, viewer, calibration
(M8), analysis-side batch runs, touching existing tests or any value in other config files.
If a rule above cannot be done without touching a protected file or an existing config
value, call `handoff` with `status: blocked` and the question.
