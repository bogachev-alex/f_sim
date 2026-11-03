---
allow: crates/fsim-analysis/src/**, crates/fsim-analysis/tests/new_*.rs, config/sensitivity.json, crates/fsim-cli/src/main.rs
---
# m7-006: `fsim sensitivity`

Goal: measure how strongly one factor moves match outcomes and whether the direction and size
are sensible (`docs/07-validation.md` §8, read only that). The engine is NOT tuned and
`fsim-core` is NOT edited; the result is a table and an HTML page with statuses.

Requirements: REQ-M7-006

Read first (nothing else): `crates/fsim-analysis/src/runner.rs` (`BatchSpec`, how squads,
`TeamSetup::from_squad`, context and coach are built), `record.rs`, `aggregate.rs` (mean, CI),
`report/svg.rs` + `report/html.rs` (reuse the page skeleton and helpers), `fsim-cli`
`Batch`/`Validate` commands, `config/attributes.json`, `config/context.json`,
`crates/fsim-core/src/data.rs` (`Squad`, `PlayerData`), `positioning/team.rs` (`cohesion`,
`familiarity` fields of `TeamSetup`). No `Cargo.toml` edits, no new dependencies.

Design (`crates/fsim-analysis/src/sensitivity/`, each file < 250 lines):
1. `Factor` enum + parser: `home`, `rain`, `fatigue`, `cohesion`, `familiarity`, `attr:<name>`
   (name must exist in `config/attributes.json`, else a clear error). Each factor defines how
   to build the "low" arm and the "high" arm (values `--low`/`--high` with factor defaults in
   the config), applied through a `Tweak` carried by `BatchSpec` (add a field with a neutral
   default; existing callers and tests must keep working):
   - `home`: low = no home side, high = team A at home (context `home`, crowd from the default
     context); effect metric is A's goal difference.
   - `rain`: context `rain` low 0.0 vs high 0.8.
   - `fatigue`: team A's `stamina` attribute low 0.2 vs high 0.75 (all A players).
   - `cohesion`, `familiarity`: team A `TeamSetup` fields low 0.2 vs high 0.8.
   - `attr:<name>`: team A's players all get that attribute set to the value (clamped 0-1),
     team B untouched; defaults low 0.2, high 0.75. `--low 0.85 --high 0.95` gives the
     upper-range check of the spec.
   Both arms use the SAME seeds and the SAME generated squads (common random numbers), so
   the paired difference is as noise-free as possible.
2. Outcomes per arm and per match: A's goal difference, A's xG difference, A's points
   (3/1/0), A's pass accuracy, A's goals conceded in the last 30 minutes (periods 4-6 of
   telemetry buckets), A's total distance (km), goals in the match. The effect of a metric =
   mean of per-match paired differences (high minus low) with a 95% CI (paired,
   `1.96 * sd / sqrt(n)`).
3. `config/sensitivity.json` (serde `deny_unknown_fields`, range checks, embedded with
   `include_str!`): per factor the default `low`/`high`, and expectations as a list of
   `{metric, sign: "+"|"-", min_abs, max_abs}` checked against the effect:
   - `home`: goal_diff `+`, 0.30-0.40 (spec: +0.3-0.4 goals);
   - `rain`: pass_accuracy `-`; goals ratio high/low >= 0.7 (use an expectation type
     `ratio_min` on `goals_per_match`, 0.7);
   - `fatigue`: conceded_last30 `-` (more conceded late with low stamina, i.e. high minus
     low is negative), distance `+`;
   - `cohesion`, `familiarity`: goal_diff `+`, max_abs 0.5 ("noticeable but small");
   - `attr:*` default expectation: goal_diff `+`, min_abs 0.0, with a `neutral_attrs` list
     (`aggression`, `temperament`, `work_rate`, `flair`, `bravery`, `big_matches`,
     `consistency`, `leadership`, `pressure_handling`, `natural_fitness`, plus goalkeeping
     attributes when tested on outfielders only is NOT a concern: keep GK attrs expected `+`)
     whose status is `info` (no sign expectation). Write these as data, not code.
   Status per expectation: `ok` (sign right and within [min_abs, max_abs]); `wrong_sign`;
   `too_small`/`too_large`; `inconclusive` if the CI covers 0 and the sign cannot be told
   (report it, do not fail); `info` for neutral attributes.
4. `fsim sensitivity --factor <f> [--low X --high Y] [--n 300] [--threads] [--seed] [--out
   <path>]` prints the table: factor, arms, per-metric low mean, high mean, effect ± CI,
   expected, status. `--all` runs: home, rain, fatigue, cohesion, familiarity and every
   attribute (0.2 vs 0.75; `--n` default for `--all` is 100), prints a compact summary table
   (one row per factor/attribute: goal-diff effect ± CI, status) and writes one HTML page
   (default `data/reports/sensitivity.html`) using the m7-005 skeleton: summary, then one
   table with an effect bar (point + CI whisker, zero line) per row; statuses as text and
   colour. Exit code 0.

Tests `crates/fsim-analysis/tests/new_sensitivity.rs` (+ unit tests):
1. Parser: all factor names, `attr:pace` ok, `attr:nonsense` error, defaults from config.
2. Paired effect: crafted per-match values give hand-computed effect and CI; identical arms
   (`low == high`) give exactly zero effect for every metric (this also proves the same seeds
   and squads are used).
3. Expectation statuses: each branch (ok, wrong_sign, too_small, too_large, inconclusive,
   info) from crafted effects and a crafted expectation set.
4. Config: embedded file parses; every `attr:` default exists in attributes; malformed file
   (unknown field, `min_abs > max_abs`, unknown factor) rejected.
5. Determinism: a real `home` run with n=8 gives equal output for 1 and 4 threads and on
   repeat; `fatigue` and `attr:finishing` n=8 run end to end without panic.
6. HTML: the sensitivity page for a crafted result contains every row, no `<script`, balanced
   `<svg`, escaped labels.

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; no `fsim-core` edits; golden hashes unchanged
- printed `fsim sensitivity --all --n 40 --threads 8` summary (or the largest `--n` that runs
  in a few minutes) and the `home` and `rain` full tables in the handoff notes; do not tune
- new files < 250 lines each

Out of scope: engine changes, tuning, matchup / style recognition (M9-M10), budgets (m7-007).
