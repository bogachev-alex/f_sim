---
allow: crates/fsim-core/src/clock.rs, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/match.json, crates/fsim-cli/src/main.rs, crates/fsim-wasm/src/lib.rs
---
# m6-002: match structure (halves, half-time, added time, full time)

Goal: `LiveMatch` plays a real match: first half, half-time, second half, added time from
stoppages, then finishes cleanly. Spec: `docs/06-match-rules.md` §3 last bullet (added time)
and §5 (recovery in pauses). No side swap (teams keep their attack direction; the viewer
and `team_to_world` assume it).

Requirements: REQ-M6-002

Read first (nothing else): `live_match.rs`: `LiveMatch` struct, `new`, `step`, `run`,
`kickoff`, `BallState::Dead` handling (`start_dead`, `update_dead`), `recover` (added in
m6-001), `MatchStats`; `config/perf.rs` + `config/physics.rs` for `time.half_minutes` and
config style; `embedded.rs`; `fsim-cli/src/main.rs` match command (`--minutes`).

Design:
- New `src/clock.rs` (< 250 lines): `enum Phase { FirstHalf, HalfTime, SecondHalf, Finished }`,
  `struct MatchClock { phase, half_end_tick: u32, added_s: [u32; 2], stoppage_ticks: u32,
  kicked_off_first: u8 }` with pure functions: `accumulate(stoppage ticks)`, `added_time_s(cfg)`,
  `should_end_half(tick, ball_dead_or_loose)`.
- New config `config/match.json` + `config/match_rules.rs` named `MatchConfig` (serde,
  deny_unknown_fields, range checks; registered in `Config` and `embedded.rs`; embedded test
  must pass). Fields: `half_minutes` is already in `physics.time` (reuse it, do not
  duplicate), `stoppage_factor` (share of dead-ball time that counts, 0..1, default 0.5),
  `added_min_minutes` (default 1), `added_max_minutes` (default 6), `hard_stop_s` (extra
  seconds allowed after added time before the half is ended even if the ball is live;
  default 20), `halftime_recovery_s` (seconds passed to `recover`, default 600).
- Stoppage accounting: every tick in `BallState::Dead` adds to `stoppage_ticks` of the current
  half (goals included). Added time of a half = clamp(ceil(stoppage_s * stoppage_factor / 60),
  added_min, added_max) minutes, fixed at the 45:00 mark (half_end = regulation end +
  added time).
- Ending a half: once the clock passes the end tick, the half ends at the first moment the
  ball is Dead or Loose (never mid-carry or mid-pass-flight), or at `hard_stop_s` after the end.
- Half-time: no simulated ticks. Call `self.recover(halftime_recovery_s)`, reset positions
  with `kickoff(team, true)` for the team that did NOT kick off in the first half,
  clear shot/last_completed/intents/runs state like a kickoff already does; the tick counter
  keeps running (so tick-based match time stays continuous in the viewer: 45:00 + added is
  the end of the first half, the second half starts right after at that same tick).
- Full time: `phase = Finished`; `step()` becomes a no-op after that (no tick increment, no
  frame). Add `pub fn is_finished(&self) -> bool`, `pub fn phase(&self) -> Phase`,
  `pub fn run_full(&mut self)` that steps until finished (with a safety cap in ticks derived
  from config max values), and `pub fn clock(&self) -> &MatchClock`.
- `MatchStats`: `added_time_s: [u32; 2]` (set when each half's added time is fixed).
- CLI `fsim match`: if `--minutes` is omitted run `run_full` (full match with halves) and
  print `тайм 1: добавлено N мин`, `тайм 2: добавлено N мин`, final minute; with `--minutes`
  keep current behavior (flat tick run) so old comparisons stay valid. Check how
  `minutes` is defined in clap (it has a default now): make it `Option<f32>` or add a
  `--full` flag, whichever keeps existing scripts (`just`, AGENTS.md examples with
  `--minutes 90`) working unchanged.
- WASM `Engine::live`: nothing required; but `run_to` must not panic after Finished
  (frames stop being produced).
- Wall time: halves are only ticks, so the speed budget is unchanged.

Tests `tests/new_match_structure.rs`:
1. Pure clock: added time = clamp as specified for several stoppage values; end-of-half rule
   waits for dead/loose ball but not past the hard stop.
2. Seeded full match: ends with phase Finished; tick count in
   `[2*half_minutes*60*hz, (2*half_minutes + 2*added_max + 1)*60*hz]`; `step()` after finish
   does not change tick or state; the second-half kick-off team is the opposite of the first;
   goals counter never decreases across half-time; both added times are in
   `[added_min, added_max]`.
3. Half-time recovery: mean fatigue right after half-time is lower than right before it
   (read `dynamics()`), and positions equal the kickoff formation.
4. Determinism: two runs with the same seed give identical stats + final state hash.

Acceptance:
- `verify fast fsim-core`, then `verify full` pass
- `cargo run -q --release -p fsim-cli -- match --seed 1` prints both added times, finishes,
  and takes < 0.5 s (put the output and time in handoff notes)
- Golden hashes: they should change only if behavior before minute 45 changed; if you
  update `determinism.rs`, say why in notes (expected: unchanged)

Out of scope: side swap, extra time and penalties shoot-out, substitutions, injuries, referee
decisions (fouls), viewer clock display, calibration.
