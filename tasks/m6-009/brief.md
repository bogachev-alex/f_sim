---
allow: crates/fsim-core/tests/new_*.rs, crates/fsim-core/src/live_match/debug.rs, crates/fsim-core/src/positioning/team.rs, crates/fsim-wasm/src/lib.rs, crates/fsim-wasm/tests/new_*.rs, crates/fsim-cli/src/main.rs, scripts/wasm-determinism.mjs, justfile, docs/agents/codemap.md, docs/agents/rules-coverage.md
---
# m6-009: rule scenarios, full-match determinism native == WASM, time budget

Goal: close M6. (A) every rule of M6 has at least one unit scenario in `cargo test`; (B) a
full match (two halves, added time, context, coach) is bit-identical native vs WASM; (C) the
time budget is enforced by a gate. No gameplay changes.
Requirements: REQ-M6-009

Read first (nothing else): `docs/09-milestones.md` M6 row, `docs/06-match-rules.md`,
existing `crates/fsim-core/tests/new_*.rs` (names only: `grep -n "^fn "` per file),
`scripts/wasm-determinism.mjs`, the `wasm-determinism` recipe in `justfile`, `fsim-wasm/src/lib.rs`
(`match_hash`), `fsim-cli/src/main.rs` (`determinism`, `match`), `config/perf.json`,
`live_match.rs` root `run_full`/`with_context`/`set_coach`, `live_match/debug.rs`.

## A. Rule coverage
1. Write `docs/agents/rules-coverage.md`: a table `rule -> test file::test name` for every
   rule below. Find existing tests first (grep); never duplicate one.
2. For every rule with NO test, add a small deterministic scenario in
   `tests/new_rules_gaps.rs` (new file; use existing `debug_*` hooks, add `#[doc(hidden)]`
   hooks to `live_match/debug.rs` only if truly needed and list them in the handoff).
Rules to cover:
- Structure: kick-off, kick-off after a goal by the conceding team, halves and half-time
  restart, added time from dead-ball ticks, match ends only at a dead ball/loose ball after
  added time, second half attack direction unchanged (known deliberate).
- Offside: flag at the moment of the pass, onside from a goal kick / throw-in / corner, not
  offside in own half or level, run clamped to the line.
- Referee: foul from a tackle attempt, advantage played and called back, yellow, second yellow
  = red, direct red, sent-off player parked and never acts, strictness and home-bias effect on
  foul/card counts (monotone over seeds).
- Restarts: throw-in (taker, 2 m rule layout), goal kick (short and long), corner (near/far,
  keeper participation), direct and indirect free kick with wall (>= 9.15 m, wall count by
  distance), penalty (taker, keeper, box rule), foul by an attacker in the opponent box is a
  normal free kick.
- Keeper: bisector, rush-out, cross claim/punch only in area, distribution.
- Dynamics: fatigue lowers effective skills and recovers in pauses, confidence up/down,
  morale after goals/cards with `leadership` smoothing, day form spread by `consistency`.
- Context: rain, wind, temperature, pitch quality, home + crowd, stakes, referee profile each
  change the intended quantity in the intended direction; neutral context == default match.
- Coach: off by default (hash equal), subs at dead balls/half-time, style shift rules.
Existing tests may already cover many; the table is the deliverable. If a scenario exposes a
real bug (the rule is not implemented as documented), do NOT fix it: record it in the
handoff `questions` with a minimal reproduction and make the test `#[ignore = "bug: ..."]`
only if the brief owner must decide; otherwise stop with `status: blocked`.

## B. Full-match determinism native == WASM
1. `TeamSetup::uniform_with_bench(cfg, formation, style, value, bench_n)`: like `uniform`,
   plus a synthetic bench of `bench_n` players (attributes `value` shifted per bench index by
   a small fixed deterministic pattern, documented). `uniform` stays as is (no bench).
2. `fsim-wasm`: `full_match_hash(seed: u64, style_a: &str, style_b: &str, home: i32,
   rain: f32, coach: bool) -> Result<String, JsError>`: builds 4-3-3 uniform-with-bench teams,
   `MatchContext` from the args (home -1 = none), `run_full`, returns the hex of
   `state_hash` mixed with the final score, card counts and substitution counts (define one
   `LiveMatch::result_hash()` helper in the root or `debug.rs`; same function used by the CLI).
3. `fsim determinism --full [--seed N] [--home 0|1] [--rain R] [--coach]` prints the same
   hash natively.
4. `scripts/wasm-determinism.mjs` and the `wasm-determinism` recipe get three more checks:
   (seed 1, positional vs gegenpress, no context), (seed 7, home 0, rain 0.6, coach off),
   (seed 3, home 1, rain 0.2, coach on, direct_long_ball vs positional). All must match.
5. Native golden test `tests/new_full_match_golden.rs` for the same three configs
   (constants in the test file, comment saying they are regenerated deliberately; failing
   message tells how); also checks repeat equality and that different seeds differ.
   `just check` already runs `wasm-determinism`.

## C. Time budget
1. `fsim match` gains `--check-budget`: runs the full match 3 times (same seed, in process),
   takes the minimum elapsed of the runs, prints it and exits non-zero if it exceeds
   `perf.match_budget_s` from `config/perf.json` (embedded config, no new number).
   Include `--coach` and a context in at least one scenario.
2. `justfile`: recipe `budget` runs `--check-budget` for seeds 1, 2, 3 (one with `--coach`,
   one with `--home A --rain 0.5`) on the release CLI, and `check` depends on it.
3. Report the measured minima in the handoff notes.

Tests/acceptance:
- `verify fast fsim-core`, `verify full` pass; `just wasm-determinism` and `just budget` pass
  (run them via `verify full` or document why not); alloc test passes
- NO golden hash in `determinism.rs` changes (no gameplay change); no existing test edited
- `docs/agents/rules-coverage.md` complete, every row points at a real test name
- Update the `docs/agents/codemap.md` with the M6 modules: dynamics, clock, context, rules,
  referee, setpieces, aerial, keeper, coach, live_match/* (one line each)

Out of scope: gameplay or config changes, tuning, viewer, calibration (M8), fsim-gen wiring.
