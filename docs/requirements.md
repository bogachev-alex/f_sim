# Requirements registry

Ids are cited in briefs, commits (`Refs:`) and `tasks/<id>/handoff.json`. Status comes from evidence (verify result, test, `fsim` output), never from claims. Only Claude edits this file.

## Cross-cutting (always apply)
- REQ-DET-001 Same seed and config give identical state hashes natively and in WASM (`just wasm-determinism`).
- REQ-ALLOC-001 No heap allocation inside the match/scenario tick after warm-up (`tests/alloc.rs`).
- REQ-BUDGET-001 A 90-minute match takes at most `perf.json: match_budget_s` on one core (`verify budget`).
- REQ-CFG-001 Tunable coefficients live in `config/*.json`; config loading validates ranges and rejects unknown fields.
- REQ-TEST-001 Existing tests are unchanged and green (`verify full`).

## M5 Decision strength (docs/03-decisions.md §4-5, docs/04-off-ball.md §4)
- REQ-M5-001 One-move lookahead: utility `U = U1 + gamma * max U2` with gamma from `vision`/`decisions`, disabled below a threshold.
- REQ-M5-002 Combinations emerge: wall passes and pass-into-pass occur in `live_match` statistics (counted in `fsim match`).
- REQ-M5-003 Off-ball runs (behind the line, overlap, checking to the ball) start when the carrier decides, with offside control.
- REQ-M5-004 Team intent chosen every 1-2 s; a change forces re-decision.
- REQ-M5-005 Viewer layers for candidates, runs and intent.

## M6 Full match (docs/06-match-rules.md, docs/01-data-model.md §7-8)
Order of work: dynamics -> match clock/halves -> context -> offside -> referee -> set pieces -> keeper -> coach. Each is one brief; new logic goes in new modules, `live_match.rs` only gets thin hooks.
- REQ-M6-001 Player dynamics: fatigue (intensity/sprints, stamina/natural_fitness/temperature, recovery in pauses, up to -30% physical skills, concentration and decision temperature), confidence, morale (leadership smoothing), day form `N(1+shifts, sd)`; effective skills recomputed once per game minute and on events.
- REQ-M6-002 Match structure: two halves, half-time (fatigue recovery), added time from stoppages, full 90+ minute match ends cleanly.
- REQ-M6-003 Match context from config (weather, pitch, home/crowd, stakes, referee profile) wired into the models that the spec names.
- REQ-M6-004 Offside at the moment of the pass with small error; restart is an indirect free kick.
- REQ-M6-005 Referee: fouls from duel outcomes, cards (second yellow, rare direct red), advantage, added time.
- REQ-M6-006 Set pieces, built in four tasks (m6-006a throw-ins + goal kicks + restart layouts; m6-006b corners + aerial duels in a crowd; m6-006c direct/indirect free kicks with wall; m6-006d penalties + foul-in-the-box rule): throw-ins, goal kicks, corners, direct/indirect free kicks with wall, penalties; schemes from team config; aerial duels in a crowd with blocks.
- REQ-M6-007 Goalkeeper: bisector positioning, rush-out and 1v1, crosses, distribution (short/long by style and pressure).
- REQ-M6-008 Coach AI: substitutions (fatigue, yellow-carded defender, score after 60'), score-based style shifts after 70', half-time metric analysis, `no_coach` mode (default for matchup analysis).
- REQ-M6-009 Unit scenarios for every rule above pass in `cargo test` (one test file per rule), full match runs deterministic (native == WASM) within the time budget.
