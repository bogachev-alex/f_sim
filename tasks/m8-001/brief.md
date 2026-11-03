---
allow: crates/fsim-analysis/src/calibrate/**, crates/fsim-analysis/src/lib.rs, crates/fsim-analysis/tests/new_*.rs, config/calibration.json, crates/fsim-cli/src/main.rs, .gitignore, docs/agents/codemap.md
---
# m8-001: `fsim calibrate` (CMA-ES with common random numbers and a holdout sample)

Goal: the calibration tool of `docs/07-validation.md` §11 (read only that section and the
`calibrate` line at the top). It does not change the engine or any config file by itself; it
searches parameter values and writes them to `data/calibration/`. Requirements: REQ-M8-001

No new dependencies, no `Cargo.toml` edits, no `fsim-core` edits (use its public API:
`Config::load_from(&dyn ConfigSource)`, `ConfigSource` trait). Random numbers for the optimiser
come from a small hand-written splitmix64/xoshiro in the tool (it is not a match stream).

Read first (nothing else): `crates/fsim-analysis/src/{runner,validation,targets,aggregate}.rs`
and `validation/mod.rs` (`Validation` rows and statuses), `config/targets.json`, `fsim-cli`
`Batch`/`Validate` commands (how `cfg`, `gen`, `spec` are built), `fsim-core/src/config/mod.rs`
(`ConfigSource`, `load_from`, `FsSource`).

Design (`crates/fsim-analysis/src/calibrate/`, every file < 250 lines):
1. `config.rs` + `config/calibration.json` (serde `deny_unknown_fields`, range checks):
   ```
   { "params": [ {"file":"decision","path":"pass.angle_sigma_worst_deg","lo":2.0,"hi":12.0}, ... ],
     "pairs":  [["balanced","balanced"],["positional","gegenpress"],["wing_play","low_block_counter"],["direct_long_ball","positional"]],
     "eval":   {"matches_per_pair": 30, "seed0": 5000, "seed_stride": 100000, "home": "alternate"},
     "weights":{"aggregates":1.0,"distributions":0.5,"ranges":0.7,"orderings":0.5,"pathologies":1.0,"centre_pull":0.05},
     "cmaes":  {"population":14,"sigma0":0.25,"max_generations":60,"seed":1,"penalty":1000000.0},
     "holdout":{"seed0":900000,"matches_per_pair":60,"every":10} }
   ```
   `file` is a config file name without `.json` under the config dir (`decision`, `defense`,
   `physics`, `positioning`, `dynamics`, `referee`, `setpieces`, `keeper`, `aerial`, `context`,
   `xt_grid`... any `*.json`), `path` a dotted path (array indices allowed, e.g. `xg.0`).
   Initial point = the current value in the config dir; the search space is normalised to
   [0,1] per parameter by `lo`/`hi`. The file ships with exactly the six params above plus
   `decision:utility.min_pass_success` (0.3..0.9); the owner extends the list later.
2. `params.rs`: `OverlaySource { base_dir, patches }` implementing `ConfigSource`: `read()`
   returns the base file text with the patched values substituted (parse to
   `serde_json::Value`, set by path, serialise); `list()` delegates. A missing path or a type
   mismatch is a clear error. `fn build_config(&self, values: &[f64]) -> Result<Config,String>`.
   A config that fails range checks is NOT an error for the search: its objective is
   `cmaes.penalty`.
3. `cmaes/`: full CMA-ES (Hansen 2016 formulas: weighted recombination, cumulation paths,
   rank-one and rank-mu covariance update, step-size control, eigen decomposition every
   generation via a hand-written Jacobi eigen solver for symmetric matrices, n <= 40),
   bound handling by clipping to [0,1] for evaluation plus a quadratic penalty on the clipped
   distance added to the objective. `ask(&mut self) -> Vec<Vec<f64>>`, `tell(&mut self, f:
   &[f64])`, state `Serialize/Deserialize` for checkpoints. Deterministic for a given seed.
4. `objective.rs`: `fn objective(v: &Validation, w: &Weights) -> Breakdown { total, parts }`
   from the m7-004 `Validation`. Each term uses `t = ln(1 + d)` where `d` is a normalised
   deviation: aggregates and ranges: distance outside `[lo,hi]` divided by `(hi - lo)` (0 inside);
   distributions: `max(0, ks - max_ks) / max_ks`; orderings: 1 per failed ordering; pathologies:
   `max(0, value - max) / max`. Add `centre_pull * sum(|x - mid| / (hi - lo))` over aggregates
   and ranges so the optimiser prefers the middle of a range over its edge. `total` is the
   weighted sum; `parts` are returned for printing.
5. `driver.rs`: `evaluate(values, gen) -> Breakdown`: for every pair in `pairs` run
   `run_batch` with `matches_per_pair` matches, seeds `eval.seed0 + gen * 1000 + pair_index *
   seed_stride` (so ALL candidates in generation `gen` see identical seeds: common random
   numbers; seeds change between generations to avoid overfitting one sample), concatenate
   the records and call `validate`. Candidates are evaluated one after another; each batch
   is already parallel over matches. Every `holdout.every` generations (and at the end) evaluate
   the current best and the initial point on the holdout seeds and print both. Prints one line
   per generation: generation, best/median objective, sigma, elapsed. Writes after each
   generation `data/calibration/state.json` (checkpoint), `best.json` (list of
   `{file,path,value}` for the best candidate by holdout-checked objective; also the objective
   breakdown) and `history.csv`.
6. CLI `fsim calibrate [--config config/calibration.json] [--dir config] [--out
   data/calibration] [--eval] [--generations N] [--resume]`:
   - `--eval`: no search; evaluate the current config once on the training seeds of
     generation 0 and on the holdout seeds and print the full breakdown (all parts, plus the
     aggregate table values) then exit;
   - default: run the search for `max_generations` (or `--generations`), `--resume` continues
     from `state.json`. Ctrl-C safe because of per-generation checkpoints.
   - at the end print a baseline-vs-best table (training and holdout objective, and the
     parameter values old -> new).
   Add `/data/calibration/*` with a `.gitkeep` exception to `.gitignore`.

Tests `crates/fsim-analysis/tests/new_calibrate.rs` (+ unit tests; keep them fast, < 60 s total in debug):
1. CMA-ES: sphere (n=5, start 0.8 everywhere, optimum 0.3) reaches f < 1e-8 within 150
   generations; Rosenbrock in [0,1]-scaled form (n=4) reaches f < 1e-3 within 400 generations;
   deterministic for a fixed seed (equal histories); a different seed differs.
2. Jacobi eigen solver: reconstruction `B D B^T` equals the input within 1e-9 for a random
   symmetric 6x6; eigenvectors orthonormal.
3. Bound handling: candidates outside [0,1] are clipped for evaluation and penalised.
4. Overlay: patching a nested key, an array element, a value out of `lo..hi` still builds when
   the engine accepts it, an unknown path errors clearly, a value the engine rejects (e.g.
   `decision:utility.risk_weight` 9.0) yields the penalty objective, base files untouched.
5. Objective: hand-computed `ln(1+d)` terms for crafted `Validation`s (inside range = 0,
   outside = known value, centre pull), weights respected.
6. Config file: shipped `config/calibration.json` parses and every param path exists in the
   config dir with a value inside its `lo..hi`; malformed variants rejected (unknown field,
   `lo >= hi`, empty pairs).
7. End to end: `population 4`, `matches_per_pair 2`, one pair, one generation, `holdout`
   matches 2: runs, writes `state.json`, `best.json`, `history.csv` into a temp dir,
   deterministic on repeat; `--resume` logic continues generation numbering (test the
   library function).

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; golden hashes unchanged; no `fsim-core` edit
- `fsim calibrate --eval` output in the handoff notes (it should show a huge objective: the
  engine is uncalibrated); then run `fsim calibrate --generations 2` with a temporary config
  of population 6 and `matches_per_pair` 6 and paste the per-generation lines
- document the commands in `docs/agents/codemap.md` (two lines)

Out of scope: choosing the parameter list (owner does), tuning, engine changes, report HTML for
calibration, changing `targets.json`.
