# Known issues and deferred decisions

Maintained by Claude. Each item says where it came from and when to resolve it. Calibration items belong to M8 (`docs/07-validation.md`): do not tune them inside feature tasks.

## Calibration gaps (M8)
- Goals: about 27-31 per 90-min match (seeds 1-3), target about 2.7. Shots 45-88 per team (target about 12), xG per shot about 0.22 (target about 0.10). Since M4.
- Pass accuracy 43-51% (target 75-88%). Since M4; likely the main driver of the shot and goal inflation (constant turnovers high up the pitch).
- Fouls 23-37 per team per match (real about 11); reds in 2 of 3 seeds (real about 0.1 per match). From m6-005, driven by duel volume.
- Offsides about 11-13 per team per match (real 2-4). From m6-004.
- Morale and confidence saturate (0.03 / 0.99) in lopsided scores. From m6-001; recheck after goals are calibrated.

## Behavior to revisit
- Free kicks (m6-006c): 23-38 direct and 7-19 indirect free kicks per team per match, but only 1-3 shots and 0 goals from them (seeds 1-3); the taker mostly passes. Fine for now; recheck conversion once fouls are calibrated (real: about 11 fouls per team).
- Corners (m6-006b): goals from corners are far too frequent (seed 1: 4 goals from 9 corners for team A; seeds 1-3 about 7 of 29, the test only bounds 0.25, real about 0.03). Corner counts are low (1-9 per team) and almost no short corners (0 in seeds 1-3). Aerial duels won: 22-51 per team per match, header shots only 1-3. Total goals rose again to 21-35 per match. All calibration (M8), but watch that goals/shots do not mask rule bugs.
- Set pieces (m6-006a): goal kicks are almost all short (seeds 1-3: 0-2 long of 5-24 per team) even for the default styles; throw-in success about 45-55%; 21-48 throw-ins per team per match (real about 20). Goal-kick style split is only tested between `positional` and `direct_long_ball`. Recheck after pass accuracy is calibrated.
- Team intent changes on about 70% of re-evaluations (`intent.commit_margin = 0.0`, forced re-pick after `max_hold_s`). m5-003. Tune with the viewer layer open.
- Off-ball runs: only about 3% end with the runner receiving the ball; behind-the-line runs dominate (about 220 vs 22 overlaps). Passes are not aimed at run destinations. m5-004.
- Advantage is never played at the default referee profile: `advantage_allowed` needs `tendency > advantage.min_tendency` and both are 0.5. Lowering `min_tendency` to 0.3-0.4 changes the golden hashes. m6-005.
- Keeper (m6-007): rush-outs are rare (1-5 per team per match, about 27% won) and long goal kicks follow style (A 0 long, B 40-60% in seeds 1-3). DSH retuned `dynamics.fatigue.stamina_gain` 0.50->0.482 and `free_kick.shot_max_m` 32->45 (made in-range free kicks shoot) only to keep old full-match tests green; revisit in M8. `tests/new_keeper.rs` has 3 of the 7 briefed tests (no rush/1v1 monotonicity, goal-kick spread, full-match keeper-area test); `live_match.rs` grew about 600 lines (keeper hooks): split it.
- Penalties (m6-006d): 1-3 per team per match in seeds 1-3 (real about 0.3 per match total), conversion 7 of 9 there; no shoot-outs, encroachment, handball or goal-denial reds.
- No side swap in the second half (teams keep their attack direction). m6-002, deliberate.
- Pitch size is not varied by the match context. m6-003, deliberate.
- Goalkeepers cannot be sent off; no outfield player takes the gloves. m6-005, deliberate.

## Verification gaps
- m5-005: the Runs layer was not seen drawn in a real browser (candidates and intent layers were). Parsing is unit-tested. Check once at M11.
- `tasks/m5-005/handoff.json` was written by hand after a DSH transport error; evidence is my own `just check`.

## Code health
- `crates/fsim-core/src/live_match.rs` is about 2,240 lines. Split into `live_match/` submodules in a cleanup task before M6 ends.
- `crates/fsim-core/src/dynamics/mod.rs` is 274 lines (limit for new files is 250).
- Duplicated lookahead block in `decision::decide` and `decision::explain`.

## Tooling
- DeepSeek API drops connections now and then (`TRANSPORT`, `/models` timeouts). `scripts/dsh_run.sh` retries up to 3 times in the same clone.
- DSH handoff `summary` is limited to 600 characters (stated in `AGENTS.md`).
- `main` is ahead of GitHub (pipeline commits, M5, M6 so far): not pushed.
