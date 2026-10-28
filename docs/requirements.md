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
