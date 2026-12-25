# Known issues and deferred decisions

Maintained by Claude. Each item says where it came from and when to resolve it. Calibration items belong to M8 (`docs/07-validation.md`): do not tune them inside feature tasks.

## Calibration gaps (M8)
- Sensitivity (m7-006, `fsim sensitivity`, mirror `balanced` vs `balanced`, n=200): team A beats team B by about 2.35 goals per match with identical styles and equal-quality generated squads, so there is an A/B asymmetry (kick-off order, attack direction, squad generation seed or a team-index bug); goals per match 48.8. The home factor needs a crowd (`context.json` default `crowd_fill` is 0, home effect is morale/confidence times crowd): with crowd 0.7 the goal-difference effect is -0.005 +- 1.3 at n=200, so it is not measurable below several thousand matches; the xG-difference effect is +0.37 +- 0.94. Spec target +0.3-0.4 goals. With the default positional vs gegenpress pairing the first run showed -11 goals (style gap, not squads). Attribute sensitivity at n=40 showed huge effects (pace +19 goals diff, tackling +17) and passing -7 (wrong sign): all calibration.
- `fsim batch` validation sections (m7-004, 40-100 matches): distributions far off for total goals (KS 0.87), shot xG (0.47), passes per possession (0.50), shot distance (0.25); goals by period and pass length close. Physics: field players 16 km, 180 sprints (target 15-60), full-backs 17.2 km and 281 sprints; CB 12.8 km is the lowest and CM > CB, so ordering holds. 1:0/1:1 are not the modal scorelines. Pathologies red: swarm 4.7 (max 3.5), stuck ball up to 41 s (max 8 s, real bug-like), empty central box 76% (max 25%), goals without shot 3.3% (max 2%). Shots in the box 94.5% (target 80-85%), six-yard share 8.4%.
- `fsim batch --n 100` (m7-003, generated equal squads): 13 of 13 aggregates outside targets: goals 42/match, draws 0%, shots 70/team, passes 593/team, pass accuracy 41%, fouls 52, offsides 24, corners 13.6, yellows 3.0, set-piece goal share 14%. Throughput 14.7 matches/s on 8 threads (10,000 matches about 11 min, budget 15). 'Favourite does not win' needs unequal squads, not yet measured.
- Physics (m7-001 telemetry, seed 1): outfield players cover 15.5-16.4 km per match (real 9.5-12 km), top speed 8.2 m/s.
- Goals: about 27-31 per 90-min match (seeds 1-3), target about 2.7. Shots 45-88 per team (target about 12), xG per shot about 0.22 (target about 0.10). Since M4.
- Pass accuracy 43-51% (target 75-88%). Since M4; likely the main driver of the shot and goal inflation (constant turnovers high up the pitch).
- Fouls 23-37 per team per match (real about 11); reds in 2 of 3 seeds (real about 0.1 per match). From m6-005, driven by duel volume.
- Offsides about 11-13 per team per match (real 2-4). From m6-004.
- Morale and confidence saturate (0.03 / 0.99) in lopsided scores. From m6-001; recheck after goals are calibrated.

## Behavior to revisit
- Pathology counters (m7-002, seed 1): 2 goals without a registered shot in the possession per match in seeds 1-6 (0-3; probably follow-ups after a save, not verified; threshold test is <=10% of goals); empty central box in 72% of attacking-third seconds; longest stuck ball 10.6 s; jitter 0.04, swarm 4.6 players within 10 m. Thresholds come with m7-004; judgement belongs to M8.
- Free kicks (m6-006c): 23-38 direct and 7-19 indirect free kicks per team per match, but only 1-3 shots and 0 goals from them (seeds 1-3); the taker mostly passes. Fine for now; recheck conversion once fouls are calibrated (real: about 11 fouls per team).
- Corners (m6-006b): goals from corners are far too frequent (seed 1: 4 goals from 9 corners for team A; seeds 1-3 about 7 of 29, the test only bounds 0.25, real about 0.03). Corner counts are low (1-9 per team) and almost no short corners (0 in seeds 1-3). Aerial duels won: 22-51 per team per match, header shots only 1-3. Total goals rose again to 21-35 per match. All calibration (M8), but watch that goals/shots do not mask rule bugs.
- Set pieces (m6-006a): goal kicks are almost all short (seeds 1-3: 0-2 long of 5-24 per team) even for the default styles; throw-in success about 45-55%; 21-48 throw-ins per team per match (real about 20). Goal-kick style split is only tested between `positional` and `direct_long_ball`. Recheck after pass accuracy is calibrated.
- Team intent changes on about 70% of re-evaluations (`intent.commit_margin = 0.0`, forced re-pick after `max_hold_s`). m5-003. Tune with the viewer layer open.
- Off-ball runs: only about 3% end with the runner receiving the ball; behind-the-line runs dominate (about 220 vs 22 overlaps). Passes are not aimed at run destinations. m5-004.
- Advantage is never played at the default referee profile: `advantage_allowed` needs `tendency > advantage.min_tendency` and both are 0.5. Lowering `min_tendency` to 0.3-0.4 changes the golden hashes. m6-005.
- Keeper (m6-007): rush-outs are rare (1-5 per team per match, about 27% won) and long goal kicks follow style (A 0 long, B 40-60% in seeds 1-3). DSH retuned `dynamics.fatigue.stamina_gain` 0.50->0.482 and `free_kick.shot_max_m` 32->45 (made in-range free kicks shoot) only to keep old full-match tests green; revisit in M8. Keeper tests completed and `live_match.rs` split into `live_match/*.rs` in m6-007b.
- Coach (m6-008): off by default (`LiveMatch::set_coach`, CLI `--coach`). The CLI builds uniform teams without a bench, so `fsim match --coach` shows 0 substitutions and only style shifts (the shift counter counts re-applications every 30 s, not changes); substitutions are covered by `tests/new_coach_match.rs` with hand-built benched squads (fsim-core has no fsim-gen dev-dependency). Real squads from `fsim-gen` are not wired into the CLI yet. No injuries, no keeper subs, no formation changes. The fsim-analysis one-line comment about the default Off was skipped (not in allow).
- Penalties (m6-006d): 1-3 per team per match in seeds 1-3 (real about 0.3 per match total), conversion 7 of 9 there; no shoot-outs, encroachment, handball or goal-denial reds.
- No side swap in the second half (teams keep their attack direction). m6-002, deliberate.
- Pitch size is not varied by the match context. m6-003, deliberate.
- Goalkeepers cannot be sent off; no outfield player takes the gloves. m6-005, deliberate.

## Calibration (M8) — OPEN, REQ-M8-003/004/005 not met
- Shipped behavior configs are the pre-calibration baseline plus m8-002. That baseline is far from the targets (60 balanced matches: ~50 goals/match, ~85 shots/team, passes ~550/team at accuracy ~0.41); `fsim calibrate` (CMA-ES, CRN, holdout) works and `config/calibration.json` holds the 36-param search space.
- Calibrated stage-3 configs (xG coefficients original) are in `data/calibration/stage3_config/` (untracked). They give goals ~10, shots ~28/team, accuracy ~0.57, but passes ~1000/team, field distance 15.6 km (one player 20 km: `defense.press.engage_zone_m` 92 m is a fit artifact), pingpong 11-25 and break old-bound tests (coach subs, corners count, free-kick shots, penalties conversion, `physics` arrival, telemetry sprints). Not shipped; adopting them needs those tests re-derived and the defense params bounded.
- Red pathologies in every run: ping-pong (baseline 7-9 ok, calibrated 11-25), stuck ball 14-20 s (limit 8 s; baseline before m8-002 was 47 s), empty central box 68-85% (limit 25%).
- Stage 3 reached goals 7.5 only by driving the xG coefficients to ~0 (xG 0.018 at 11 m): a compensation, rejected; `models.rs` xG test guards the shape.
- m8-002 (stalemate escape): Shield gets an escalating overstay cost after `utility.shield_max_s`, keeper exempt. Stuck ball 47 s -> 14-17 s. The escape-pass waiver (`escape_min_p` 0.55) rarely fires because `p_min` is ~0.45; residual stuck episodes are edge dribbles, not Shield.
- Engine fix found on the way: defense duty targets (cover, press, mark, counter) were not clamped to the pitch, so defenders ran off it (`defense/mod.rs` `in_pitch`).
- Old-bound tests relaxed in m8-002: `new_corners` goals-from-corners ratio 0.25 -> 0.40 (goal rate inflated pre-calibration); `new_keeper_more` keeper-with-ball check bounded by `keeper.rush.range_m` outside the box (engine does not distinguish hands from feet; a keeper reached a loose ball 17-19 m out).
- m8-003 (support options): the 5 nearest teammates offer themselves 12 m from the carrier (`positioning.json` `attack.support_*`). 60 balanced matches, seed 31000: accuracy 0.415 -> 0.541, goals 53.9 -> 45.7, shots 89.6 -> 73.4 per team, ping-pong 7 -> 8, stuck ball 17.5 -> 16.1 s. Cost: swarm 3.69 -> 4.27 (limit 3.5, already red), field distance 16.6 -> 17.3 km. The brief defaults (3 / 14 m / 0.6) gave ping-pong 19 and too few teammates near the carrier; revisit the values in the re-calibration.
- Coach fix found on the way: substitutions were only tried if the ball was dead at the exact 30 s evaluation tick, so short stoppages were missed (up to 46 in one match) and a team could finish without a change. Now tried on every stoppage (`live_match/coach_flow.rs`, `tests/new_coach_stoppage.rs`). Each change uses its own window and `min_gap_s` is 60 s, so a team can spend its 3 windows within a few minutes: recheck timing in calibration.
- `throughput_smoke` (16 matches in 30 s, debug build) and `just budget` measure wall time and fail on a loaded machine: run them alone on an idle one. m8-003 first cost about 13% CPU per match, which only an idle machine showed; after optimising `positioning/support.rs` it is about 5% (`fsim perf` limit is +10% over the baseline).
- Next: pass reception/interception mechanics (accuracy 0.54), edge-dribble stalemates, then bounded re-calibration (cap `engage_zone_m`, keep physics at real values) and adoption together with updated tests.

## Verification gaps
- m5-005: the Runs layer was not seen drawn in a real browser (candidates and intent layers were). Parsing is unit-tested. Check once at M11.
- `tasks/m5-005/handoff.json` was written by hand after a DSH transport error; evidence is my own `just check`.

## Code health
- `live_match.rs` was split into `live_match/*.rs` (m6-007b): root 799 lines, children 47-432. `dynamics/mod.rs` is 274 lines; the decide/explain lookahead block is duplicated.
- `crates/fsim-core/src/dynamics/mod.rs` is 274 lines (limit for new files is 250).
- Duplicated lookahead block in `decision::decide` and `decision::explain`.

## Tooling
- m7-007 was finished by hand after the DeepSeek API dropped the stream three times (STREAM_CLOSED, empty replies, server busy). `dsh_run.sh` now retries up to 3 attempts on transport errors, server-busy and when no handoff is written. The perf baseline (`data/perf/baseline.json`) is machine-local and untracked: the regression gate only protects against slowdowns on the same machine.
- Disk space: each DeepSeek task clone builds its own `target` (several GB); remove `~/dsh-work/<id>` after a merge.
- DeepSeek API drops connections now and then (`TRANSPORT`, `/models` timeouts). `scripts/dsh_run.sh` retries up to 3 times in the same clone.
- DSH handoff `summary` is limited to 600 characters (stated in `AGENTS.md`).
- `main` is ahead of GitHub (pipeline commits, M5, M6): not pushed.
