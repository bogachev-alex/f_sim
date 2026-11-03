---
allow: crates/fsim-analysis/src/**, crates/fsim-analysis/tests/new_*.rs, config/targets.json, crates/fsim-cli/src/main.rs
---
# m7-004: distributions, physics by position, pathology thresholds

Goal: extend `fsim-analysis` so a batch yields, besides the §1 aggregates, (a) distribution
checks, (b) physics by position, (c) pathology detector verdicts, all against numbers in
`config/targets.json`, as one serializable `Validation` result (the HTML report of m7-005 will
only render it). The engine is NOT tuned and `fsim-core` is NOT edited. Spec:
`docs/07-validation.md` §2 and §9 (read only those) and the existing `fsim-analysis` sources.

Requirements: REQ-M7-004

Read first (nothing else): `crates/fsim-analysis/src/*` (m7-003: `MatchRecord`, `aggregate`,
`targets`, `runner`), `crates/fsim-core/src/telemetry.rs`, `telemetry/pathology.rs` (field
names, bin edges, consts), `config/targets.json`, `fsim-cli` `Batch` command.

Design (each file < 250 lines; split `validation/` into submodules as needed):
1. `MatchRecord` gains `pos: [u8; 22]` (position index of each global slot, order of
   `Position::ALL`) filled in the runner from the generated `TeamSetup` slots (bench
   substitutes keep the slot's position). Update `from_match`/runner accordingly; existing
   tests must keep passing (new field only).
2. Merging: `merged_telemetry(&[MatchRecord]) -> Telemetry` via `Telemetry::merge`.
3. `config/targets.json` gets new sections (serde `deny_unknown_fields`, range checks, every
   threshold here, none in code; add a `"note"` field saying values are order-of-magnitude
   references to be refined against FBref/Metrica as the spec says):
   - `distributions`: id, label, bin labels, `reference` shares (sum 1), `max_ks` threshold.
     Ids and reference shares:
     * `total_goals` (bins 0,1,2,3,4,5+): 0.07, 0.19, 0.26, 0.22, 0.13, 0.13;
     * `goals_by_period` (six 15-min periods; merge telemetry bucket 6 (90+) into period 6):
       0.15, 0.16, 0.17, 0.16, 0.17, 0.19;
     * `pass_length` (short < 15 m, medium 15-30, long >= 30 m; from the 8-bin histogram):
       0.60, 0.30, 0.10;
     * `shot_distance` (3 m bins as telemetry, 12 bins): reference decreasing from the 6-yard
       box outward: 0.04,0.14,0.18,0.17,0.14,0.10,0.08,0.05,0.03,0.03,0.02,0.02;
     * `shot_xg` (0.05 bins, 10 bins): 0.52,0.20,0.10,0.06,0.04,0.02,0.02,0.01,0.01,0.02;
     * `possession_passes` (0..=9, 10+ completed passes before the possession ends):
       0.30,0.20,0.14,0.10,0.07,0.05,0.04,0.03,0.02,0.05.
   - `ranges` (scalar checks with `lo`/`hi`): `shots_in_box_share` 0.80-0.85 (six-yard box +
     rest of penalty area), `shots_six_yard_share` 0.10-0.15, `possession_shot_end_share`
     0.08-0.12 (possessions ended by a shot / possessions), `field_distance_km` 9.5-12.0 (mean
     of outfielders), `gk_distance_km` 2.0-6.0, `field_sprints` 15-60 (mean sprints per outfielder
     per match), `field_max_speed_ms` 8.0-10.5 (mean over outfielders of the match max).
   - `orderings` (boolean checks): `cm_more_than_cb` (mean distance of CM+DM > CB), `cb_least`
     (CB mean distance is the smallest among outfield position groups), `modal_scorelines`
     (the two most frequent exact scorelines, unordered like 1:0, 1:1, are `1:0` and `1:1`).
   - `pathologies`: id, label, `max` (red above it): `jitter_rate` 0.10 (reversals/samples),
     `swarm_mean` 3.5 (mean players within 10 m), `pingpong_max` 8 (largest chain in any
     match; use the max over the batch), `stuck_max_s` 8.0, `empty_box_share` 0.25,
     `goals_without_shot_share` 0.02 (of goals), `keeper_far_share` 0.02, `long_pass_ok_share`
     0.75 (completion share of passes >= 40 m), `stretch_40m_run_s` 10.0 (max over batch).
4. `validation.rs` + submodules: `pub fn validate(recs: &[MatchRecord], targets: &Targets) ->
   Validation` with `Validation { aggregates: Vec<AggRow>, distributions: Vec<DistRow>,
   ranges: Vec<RangeRow>, physics: Vec<PositionRow>, orderings: Vec<OrderRow>, pathologies:
   Vec<PathRow>, deviations: Vec<String> }` (all `Serialize`). `DistRow` keeps bin labels,
   actual shares, reference shares, `ks`, `w1` (Wasserstein-1 on bin index, in bins) and status
   (ok if `ks <= max_ks`). `PositionRow` per position group (GK, CB, FB+WB, DM+CM, AM+W, ST):
   mean distance km, mean sprints, mean max speed. `PathRow`: value, max, status ok/red.
   Statuses reuse m7-003's style. `deviations` lists a one-line string per failing row.
   Pure distance helpers (`ks`, `w1`, `normalise`) are unit tested.
5. `fsim batch`: after the §1 table print sections `распределения` (id, KS, W1, status),
   `диапазоны`, `физика по позициям` (table), `порядки`, `патологии` (red marked with `!`),
   and at the end `отклонений: K` (all sections). `--json` writes the whole `Validation`.
   Exit code stays 0.

Tests `crates/fsim-analysis/tests/new_validation.rs` (+ unit tests):
1. `ks`/`w1`: identical -> 0; disjoint -> 1 / bins-distance; hand-computed small case.
2. `validate` on crafted records: a perfectly reference-shaped synthetic batch gives `ok` for
   the distributions it covers; a shifted one gives a failing row and a `deviations` entry.
3. Physics rows: crafted telemetry puts CMs above CBs -> ordering ok; swapped -> fail.
4. Pathology rows: each threshold flips red when the crafted counter crosses `max`.
5. Targets file: new sections parse; reference shares sum to 1 (tolerance 1e-6); malformed
   (unknown field, `lo >= hi`, shares not summing to 1) rejected.
6. A real batch of 8 matches runs end to end through `validate` without panic, deterministic
   for 1 vs 4 threads (equal `Validation` via `PartialEq`/serialization).

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; no `fsim-core` edits; golden hashes unchanged
- `fsim batch --n 100 --threads 8` full printed output in the handoff notes (do not tune
  anything when it shows many deviations)
- new files < 250 lines each

Out of scope: HTML report (m7-005), sensitivity, budgets, engine changes, tuning, favourite
metric (unequal squads).
