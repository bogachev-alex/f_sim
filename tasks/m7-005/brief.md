---
allow: crates/fsim-analysis/src/**, crates/fsim-analysis/tests/new_*.rs, crates/fsim-cli/src/main.rs
---
# m7-005: HTML report with inline SVG and `fsim validate`

Goal: render the `Validation` result of m7-004 as one self-contained HTML file in
`data/reports/` (inline SVG charts, no external resources, no scripts needed) and add
`fsim validate`. Spec: the first paragraph of `docs/07-validation.md` («HTML-отчёт в
`data/reports/` с графиками в inline SVG и таблицей цель / факт / статус») and the `fsim
validate` line; nothing else.

Requirements: REQ-M7-005

Read first (nothing else): `crates/fsim-analysis/src/validation/*.rs` (the `Validation`
types: `AggRow`, `DistRow`, `RangeRow`, `PositionRow`, `OrderRow`, `PathRow`, `deviations`),
`runner.rs` (`BatchSpec`), `fsim-cli/src/main.rs` (`Batch` command and its printing helpers).
No `fsim-core` edits, no `Cargo.toml` edits, no new dependencies (hand-written HTML/SVG
strings).

Design (`crates/fsim-analysis/src/report/`, each file < 250 lines):
1. `report/mod.rs`: `pub struct ReportMeta { title, n, seed0, style_a, style_b, formation_a,
   formation_b, home: String, coach: bool, threads: usize, elapsed_s: f64 }` and
   `pub fn render_html(meta: &ReportMeta, v: &Validation) -> String`. The output is
   deterministic: no timestamps, no hostnames; `elapsed_s` and `threads` are shown in a
   "run info" line only and are excluded from nothing else (the same input gives the same
   string).
2. `report/svg.rs`: small helpers returning SVG strings: `bar_pairs(labels, actual,
   reference, w, h)` grouped bars (actual vs reference, legend, axis ticks, accessible
   `<title>`/`aria-label`), `range_bar(value, lo, hi, ci)` a horizontal bar with the target band
   and the point estimate (+ CI whisker) for aggregates and ranges, `hbar(values, labels)` for the
   physics-by-position charts. Colours are CSS classes (`.ok`, `.low`, `.high`, `.red`,
   `.ref`, `.act`), never inline hex outside the `<style>` block.
3. `report/html.rs`: page skeleton with a `<style>` block (CSS variables for light and dark
   via `prefers-color-scheme`, mobile friendly, no horizontal page scroll, table wrappers
   with `overflow-x: auto`), HTML escaping helper `esc`, sections in this order: summary
   (deviation count, number of red pathologies, per-section pass counts), aggregates table
   «цель / факт / статус» with range bars, distributions (one chart + a KS/W1 line per
   distribution, status badge), ranges, physics by position (table + horizontal bars for
   distance), orderings, pathologies (red rows highlighted), deviations list, run info.
   Status is always shown as text AND colour, never colour only.
4. `fsim validate` (new CLI command, same batch flags as `fsim batch` plus `--out <path>`
   default `data/reports/validate.html`, `--strict`): runs the batch (default `--n 200`,
   `--home alternate`), validates, prints the compact summary (elapsed, matches/s, deviations
   count, red pathologies, report path), writes the HTML (creates `data/reports/` if needed).
   Exit code 0, except with `--strict`: exit 1 if any pathology row is red.
   `fsim batch --report [path]` writes the same report too (default path as above).

Tests `crates/fsim-analysis/tests/new_report.rs` (+ unit tests in the modules):
1. `esc` escapes `& < > " '`; a label containing `<script>` appears escaped in the output.
2. A crafted `Validation` (every section non-empty, one failing row of each kind) renders
   a page that contains every row id/label, the text of each status, the string `red` class
   for the red pathology, and all section headings.
3. Structure: `<svg` count equals `</svg>` count; no `<script`; no `http://` or `https://`
   except the single SVG `xmlns`; no `src=`/`href=` external references; page size < 500 KB
   for a 100-row crafted input.
4. Determinism: `render_html` twice on the same inputs gives equal strings; changing one row
   changes the output.
5. SVG helpers: `bar_pairs` with all-zero data and with one huge outlier renders without
   NaN/inf (`!out.contains("NaN")`), `range_bar` clamps a value outside the axis.
6. `write_report` (the function the CLI uses; put it in the library so it is testable) creates
   missing directories and writes the file into a temp dir; a real 8-match batch end to end
   produces a report file that contains `total_goals`.

Acceptance:
- `verify fast fsim-analysis`, `verify full` pass; no `fsim-core` edits; golden hashes unchanged
- `fsim validate --n 40 --threads 8 --out <tmp>/validate.html` printed summary in the handoff
  notes; report size in KB
- new files < 250 lines each

Out of scope: sensitivity (m7-006), budgets (m7-007), engine changes, tuning, JS/interactive
charts, matchup/style reports (M9-M10).
