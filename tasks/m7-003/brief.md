---
allow: crates/fsim-analysis/src/**, crates/fsim-analysis/tests/new_*.rs, config/targets.json, crates/fsim-cli/src/main.rs
---
# m7-003: batch runner, aggregates, targets, `fsim batch`

Goal: run N full matches in parallel and compare the aggregates of `docs/07-validation.md` §1
with target ranges. The engine is NOT tuned here: the output is a table «цель / факт /
статус» and a list of deviations (calibration is M8). Spec: `docs/07-validation.md` §1 and the
command list at its top (read only those).

Requirements: REQ-M7-003

The workspace dependencies are already set: `fsim-analysis` depends on `fsim-core`,
`fsim-gen`, `rayon`, `serde`, `serde_json`; `fsim-cli` depends on `fsim-analysis`. Do not
change any `Cargo.toml`; if you need another dependency, call `handoff` with
`status: blocked`.

Read first (nothing else): `crates/fsim-core/src/live_match.rs` root (`LiveMatch::new`,
`with_context`, `set_coach`, `run_full`, `stats`, `telemetry()`, `MatchStats`),
`fsim-gen/src/lib.rs` (`GenConfig::from_json`, `generate_equal_pair`, `Squad`),
`TeamSetup::from_squad`, `context.rs` (`MatchContext`), `fsim-cli/src/main.rs` (`Match` command:
how styles, formations, context and coach are built; `Gen` command: how `GenConfig` is
loaded; keep the same style), `config/perf.json`.

Design (`crates/fsim-analysis/src/`, each file < 250 lines):
1. `record.rs`: `MatchRecord` (Clone, serde::Serialize): seed, `goals: [u32;2]`, `shots`,
   `shots_on_target`, `xg: [f32;2]`, `passes`, `passes_ok`, `set_piece_goals: [u32;2]`
   (corner goals + direct free kick goals + penalty goals), `fouls`, `yellows`, `reds`,
   `offsides`, `corners`, `home: Option<u8>`, plus the whole `Telemetry` (it is `Copy`,
   m7-001/002). `MatchRecord::from_match(&LiveMatch<NoopSink>, seed, home)`.
2. `runner.rs`: `BatchSpec { n, seed0, style_a, style_b, formation_a, formation_b, quality:
   Option<f32>, home: HomeMode, coach: bool }` with `HomeMode = None | Alternate | A | B`
   (`Alternate`: team A is home on even match indices). `run_batch(spec, cfg, gen_cfg,
   formations, threads) -> Result<Vec<MatchRecord>, String>`: match i uses seed `seed0 + i`
   for both the engine and `generate_equal_pair` (equal-quality squads, random players),
   `TeamSetup::from_squad` with the bench, context = the config default context plus the
   home setting. Parallelism with a local `rayon::ThreadPoolBuilder` of `threads` threads;
   results collected BY INDEX so the output is identical for any thread count. No shared
   mutable state between matches.
3. `aggregate.rs`: pure functions on `&[MatchRecord]`: mean, sample sd, 95% CI half-width
   (normal approximation, `1.96 * sd / sqrt(n)`), proportion CI (Wilson). One function per
   §1 metric: goals per match (sum of both teams), draw share, home-win share (only meaningful
   with `HomeMode != None`), shots per team, shots-on-target share, xG per shot, passes per
   team, pass accuracy, set-piece goal share, fouls per match, yellows per match, offsides per
   match, corners per match. "Favourite does not win" needs unequal squads: leave it out of
   this task (listed as `not_measured` with the reason in the output).
4. `config/targets.json` + `targets.rs`: `{ "aggregates": [ {"id","label","lo","hi"} ... ] }`
   with exactly the §1 ranges (decimal point in JSON). Parsed with serde
   `deny_unknown_fields` and range checks (`lo < hi`, ids unique); embedded with
   `include_str!` so the CLI works from any directory. `Status = Ok | Low | High` from
   fact vs [lo, hi] (fact inside = ok; outside = low/high; use the point estimate, report the
   CI next to it).
5. `fsim batch` (new CLI command, uses `fsim_analysis`): flags `--n` (default 200),
   `--threads` (default = available cores), `--seed` (seed0, default 1), `--style-a`,
   `--style-b`, `--formation-a/b`, `--quality`, `--home none|alternate|A|B` (default
   alternate), `--coach`, `--json <path>` (writes records + aggregates + statuses). Prints
   elapsed time and matches/s, then the table, then `отклонений от целей: K из M`.
   Exit code 0 always (it is a report, not a gate).

Tests `crates/fsim-analysis/tests/new_batch.rs` (+ unit tests in the modules):
1. Aggregates: mean/sd/CI/Wilson on hand-computed small samples; each §1 metric function on
   crafted `MatchRecord`s.
2. Targets: embedded file parses; ids unique; status boundaries (equal to `lo`/`hi` is ok);
   a malformed file (unknown field, `lo >= hi`) is rejected.
3. Batch determinism: 8 matches with 1 thread and with 4 threads give equal records in the
   same order; the same call twice is equal; different `seed0` differs.
4. Home mode: `Alternate` marks even indices with home A and odd with home B; `None` has no
   home.
5. Throughput smoke: 16 matches complete in < 30 s on `cargo test` (debug), no panic.

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; all engine golden hashes unchanged (no
  `fsim-core` edits are allowed here)
- `fsim batch --n 100 --threads 8` printed table + elapsed in the handoff notes
- new files < 250 lines each

Out of scope: distributions/physics comparison (m7-004), HTML report (m7-005), sensitivity,
budgets, engine changes, tuning. Do not edit `fsim-core`.
