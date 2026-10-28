---
allow: crates/fsim-core/src/live_match.rs, crates/fsim-core/src/config/decision.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, crates/fsim-cli/src/main.rs, config/decision.json
---
# m5-002: combination statistics

Goal: count wall passes and pass-into-pass chains in `MatchStats` and print them in
`fsim match`, so m5-001 lookahead can be seen in numbers (REQ-M5-002). Stats only: no
behavior change, golden hashes must NOT change (if they do, you altered behavior: fix it).

Requirements: REQ-M5-002

Read first (nothing else): `live_match.rs`: `MatchStats` (struct near line 60), the pass
launch code (grep `self.stats.passes[k] += 1`) and the reception code (grep
`passes_ok[k] += 1`); `crates/fsim-cli/src/main.rs` match printing (grep `передач`).

Definitions (per team k):
- A completed pass P1 (kicker a -> receiver b, received at tick t1) is remembered
  (`last_completed: Option<{team, from, to, tick}>`, a plain field on `LiveMatch`).
- When b then launches a pass P2 at tick t2 with `(t2 - t1) / tick_hz <= combo.window_s`:
  - `chains[k] += 1` (pass-into-pass: a one-touch / quick release), and
  - if P2's receiver is `a` (the original kicker): `walls[k] += 1` (wall pass: give and go).
  - if `c.point` of P2 is beyond P1's target in attacking direction by at least
    `combo.min_gain_m`, also `forward_chains[k] += 1`.
- A completed wall additionally counts `walls_ok[k]` when P2 itself is later received.
  (Skip this one if it needs more than a few lines; then drop `walls_ok`.)
- Memory is cleared on turnover, dead ball, or goal.

Change:
1. Fields in `MatchStats`: `chains`, `walls`, `forward_chains` (all `[u32; 2]`).
2. Config section `combo` in `config/decision.json`: `window_s` 1.2, `min_gain_m` 5.0;
   struct + range checks (window 0.2..5, gain 0..30) in `config/decision.rs`.
3. Print one line per team in `fsim match`: `комбинации A: цепочек X, стенок Y, вперёд Z`.
4. New test `tests/new_combo.rs`: run a seeded 20-minute `LiveMatch` (see how existing
   tests construct one) and assert: `walls <= chains`, `forward_chains <= chains`,
   `chains <= passes`, and the stats are identical on two runs with the same seed.

Acceptance (machine-checkable):
- `verify fast fsim-core` passes, `verify full` passes
- `crates/fsim-core/tests/determinism.rs` is NOT modified (hashes unchanged)
- handoff `notes`: the printed combo line for `fsim match --minutes 90 --seed 1`

Out of scope: any behavior change, tuning, viewer, team intent, runs.
