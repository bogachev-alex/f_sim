---
allow: crates/fsim-cli/src/main.rs, crates/fsim-analysis/src/**, crates/fsim-analysis/tests/new_*.rs, justfile, scripts/wasm-budget.mjs, .gitignore, docs/agents/codemap.md
---
# m7-007: performance budgets in `just check`

Goal: enforce the budgets of `config/perf.json` (spec `docs/02-engine-core.md` §7 «Бюджеты» and
the regression rule of «Приёмы» item 7; read only those) with gates that run inside `just
check`. Existing: single full match <= `match_budget_s` (`fsim match --check-budget`, recipe
`budget`) and the zero-allocation test (`tests/alloc.rs`). Missing: batch throughput, regression
against a baseline, browser (WASM) speed. No engine changes, no `fsim-core` edits, no
`Cargo.toml` edits, no new dependencies.

Requirements: REQ-M7-007

Read first (nothing else): `config/perf.json`, `justfile` (`budget`, `wasm-determinism`,
`check`), `fsim-cli/src/main.rs` (`Match --check-budget`, `Batch`), `fsim-analysis/src/runner.rs`
(`run_batch`), `fsim-wasm/src/lib.rs` (`Engine::live`, `run_to`, `tick`, `info`),
`scripts/wasm-determinism.mjs` (how the node package is loaded), `PerfConfig` in
`fsim-core/src/config/perf.rs` (field names; read-only).

Design:
1. Batch throughput gate: `fsim batch --check-budget [--n 48]` (n default 48): runs the batch
   with `threads = min(batch_cores, available cores)` (>= 1), measures wall time, computes the
   per-core time per match `t = elapsed * threads / n` and the projection
   `projected_min = batch_matches * t / batch_cores / 60`. Prints the numbers; exit code 1 if
   `projected_min > perf.batch_budget_min`. Use the embedded `Config`'s `perf` (no new
   numbers). Take the best of 2 batches to reduce noise. The recipe `budget` runs it.
2. Regression gate: new command `fsim perf [--update]` (or `--check`, default): measures
   (a) `full_match`: minimum of 5 in-process full matches of seed 1 (release, warm), and (b)
   `batch_core_s`: the per-core time per match from item 1 with n = 24. Baseline file
   `data/perf/baseline.json` ({"full_match_s": .., "batch_core_s": ..}, git-ignored via
   `/data/perf/*` with a `.gitkeep` exception like `data/reports`). Behavior: `--update`
   writes the file; default check: if the file is missing, write it, print "baseline created"
   and exit 0; otherwise fail (exit 1) when either value is more than
   `perf.full_match_regression_pct` percent above the baseline; on a first failure re-measure
   up to 2 more times and use the best. Prints baseline, current, delta %. Recipe `budget` runs
   `target/release/fsim perf` after the existing three checks.
3. WASM/browser budget: `scripts/wasm-budget.mjs <pkg-dir>` loads the node wasm package (same
   way as `wasm-determinism.mjs`), builds a live engine (`Engine.live(...)`, default
   styles, seed 1), then drives it exactly like the viewer at `perf.browser_speedup`x: each
   "frame" advances `ceil(browser_speedup * tick_hz / 60)` ticks with `run_to`, 60 frames per
   second of match time for the first 5 match minutes (enough to be representative; keep the
   whole script < 30 s). Reads `browser_speedup` and `tick_hz` from a JSON the script gets as an
   argument (the recipe passes `cat config/perf.json` and the tick rate from
   `config/physics.json` via `jq`-free node/`python3` or `fsim`—choose the simplest that works
   on this machine without new tools; node can read the two JSON files itself, so pass the
   config dir). Gate: the 99th percentile frame time < 1000/60 ms and the mean < half of that;
   print p50/p99/max/mean and exit 1 on failure. Recipe `wasm-budget` (depends on
   `wasm-check`, builds the node package into `target/wasm-pkg` like `wasm-determinism`); add it
   to `check` after `wasm-determinism`.
4. `docs/agents/codemap.md`: one line each for `fsim batch --check-budget`, `fsim perf`,
   `wasm-budget`.

Tests (`crates/fsim-analysis/tests/new_budget.rs`; put the pure logic in `fsim-analysis` so it
is testable, e.g. `budget.rs`):
1. Pure projection: `projected_min(n, elapsed, threads, batch_matches, batch_cores)` hand-computed
   values; monotone in elapsed; threads normalisation (same per-core time for 2 vs 8 threads at
   proportional elapsed).
2. Pure regression compare: within / exactly at / above `pct` threshold; zero or missing
   baseline handled; the "best of repeated measures" helper.
3. Baseline file round trip (temp dir): write, read, equal; malformed file gives a clear error.
4. A real tiny batch (n=4, threads=2) returns a finite positive per-core time.
5. (Script) `node scripts/wasm-budget.mjs --self-test` computes percentiles of a fixed array
   correctly (p99 of 1..=100 is 99) and exits 0 without needing the wasm package.

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; `just budget` and `just wasm-budget` pass
  (run them, put their printed output in the handoff notes); golden hashes unchanged
- `just check` still works end to end (the new recipes are part of it); if the WASM budget does
  not pass on this machine, report the measured numbers in `questions` and STOP, do not
  loosen the gate or edit `perf.json`
- new Rust files < 250 lines each

Out of scope: engine optimisation, `perf.json` edits, criterion changes, CI service config,
viewer changes.
