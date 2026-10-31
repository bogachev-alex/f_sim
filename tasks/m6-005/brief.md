---
allow: crates/fsim-core/src/rules.rs, crates/fsim-core/src/rules/**, crates/fsim-core/src/referee.rs, crates/fsim-core/src/referee/**, crates/fsim-core/src/lib.rs, crates/fsim-core/src/live_match.rs, crates/fsim-core/src/dynamics/**, crates/fsim-core/src/team_play.rs, crates/fsim-core/src/defense/**, crates/fsim-core/src/positioning/**, crates/fsim-core/src/decision/**, crates/fsim-core/src/config/**, crates/fsim-core/src/embedded.rs, crates/fsim-core/tests/new_*.rs, crates/fsim-core/tests/determinism.rs, config/referee.json, crates/fsim-cli/src/main.rs
---
# m6-005: referee (fouls, cards, advantage, sending off)

Goal: duels can end in fouls; the referee calls them (strictness, advantage, home bias from
the match context), shows yellow/red cards (second yellow = red, direct red rare), and a
sent-off player really leaves the pitch. Spec: `docs/06-match-rules.md` §3 (read only that).

Requirements: REQ-M6-005

Read first (nothing else): `live_match.rs`: `resolve_duels` (tackle block), `start_dead`,
`update_dead`, `RestartKind` use (added in m6-004, `rules.rs`), `MatchStats`, `context()`;
`context.rs` (`RefereeProfile`: strictness, advantage_tendency, home_bias; home team),
`dynamics/mod.rs` (`on_card`, `DynAttrs`: add `temperament`), `positioning/team.rs`
(`TeamSetup`), `defense/mod.rs` + `team_play.rs` (`apply_defense`, how the 10 outfield
players are assigned: sent-off players must be excluded), `decision/` candidates (never pass
to a sent-off player), `config/rules.rs` (m6-004 pattern for a new config file),
`embedded.rs`.

Design:
- New `src/referee.rs` (+ `referee/` submodules if needed; every file < 250 lines).
  Config `config/referee.json` + `config/referee.rs` (`RefereeConfig`, serde
  deny_unknown_fields, range checks, registered in `Config` + `embedded.rs`).
- Foul = outcome of a tackle attempt. In `resolve_duels`, once a tackle attempt happens
  (existing roll), compute `p_foul = sigmoid(f0 + f_aggr*aggression + f_temper*(temperament
  term) + f_behind*from_behind + f_fatigue*fatigue + f_lost*[tackle lost] - f_skill*tackle)`
  where `from_behind` = defender approaches within `behind_cone_deg` of the carrier's
  heading (use velocity/facing; both exist). Draw from `Stream::Referee`. On a foul:
  a bad `Duels` outcome is replaced by the foul outcome; no tackle win/loss stat for it.
- Referee call: strictness scales how likely a committed foul is whistled
  (`call_p = clamp(base_call + strictness_gain*(strictness - 0.5) + home_bias*bias_gain*
  [fouling team is the home side]... )`, neutral at the default profile (0.5/0.5/0)).
  Uncalled fouls: play continues, no stat.
- Advantage: if the fouled team keeps possession in a good state (carrier still has the ball
  or a teammate does, after the foul), and `advantage_tendency` allows, play on for
  `advantage_s` seconds; if the fouled team loses the ball or the ball goes dead within that
  window, the foul is called then (restart at the original foul spot); if they keep it, the
  advantage is played (`advantages[team]` stat, no restart), the card (if any) is still
  shown at the next stoppage or immediately (your choice; document it).
- Restart: direct free kick for the fouled team at the foul spot: add
  `RestartKind::DirectFreeKick` and use `start_dead` with taker nearest outfield player.
  A foul by the defenders inside their own box is treated as a direct free kick at the
  spot for now (penalty kicks come in m6-006; leave a clear `// m6-006:` marker).
- Cards: severity score from the same terms (+ denial of an obvious chance is NOT modeled).
  `yellow` when severity above `yellow_threshold` scaled by strictness; `red_direct` rare
  (`red_threshold` high; config). Per-player yellow counter; second yellow = red. Each card
  calls `dynamics.on_card` (extend it: card team morale, the carded player's confidence;
  config in dynamics.json is allowed only if you add `config/dynamics.json` to the
  allow list: you cannot, so put the new coefficients in `referee.json` and pass them in).
  Goalkeepers are never sent off in this version (they may be booked): document it.
- Sending off: the player leaves the play. Keep the fixed 11-slot arrays: "park" the player
  off-pitch (fixed spot behind the touchline of his own bench side), zero velocity, permanent
  lockout, `sent_off[n] = true`. Then guard EVERY place that iterates players:
  ball contact/duels/perception/pressure/pitch control, `nearest_outfield`, restarts takers,
  pass candidates and receivers (decision `Ctx` arrays: you may NOT add fields to `Ctx`;
  mark parked players by a sentinel position far outside the pitch AND make
  `rules::offside_line`, pressure, nearest-opponent and lane computations ignore sentinel
  entries), `TeamPlay::apply_defense` / Hungarian (the assignment must work with 9
  outfield players: assign the parked slot to a dummy so it takes no duty and no real duty
  stays unassigned unless there are more duties than players), formation anchors (missing
  slot's anchor must not pull teammates), runs (`runs.rs` candidates), dynamics. A red-carded
  team plays 10 (or fewer) until full time; the team may also be reduced further.
- Stats: `fouls: [u32; 2]` (committed by), `yellows`, `reds`, `advantages` (all `[u32; 2]`),
  `pub cards_log` NOT allowed (alloc); instead `pub last_card: Option<CardEvent { tick, team,
  slot, kind }>` for tests. `fsim match` prints `судья A: фолов X, ЖК Y, КК Z,
  преимуществ W` for both teams.

Tests `tests/new_referee.rs`:
1. Pure: `p_foul` increases with aggression, from_behind, fatigue and a lost tackle, and
   decreases with tackle skill.
2. Pure: card thresholds: higher strictness gives more yellows for the same severity
   samples; second yellow always red; keeper is never sent off.
3. Seeded full matches (seeds 1..=3): fouls > 0 for both teams in each seed; yellows per
   team <= 10; direct reds are rare (total reds over the 3 seeds <= 4); no panic.
4. After each foul that was called: the next state is a Dead restart for the OTHER team with
   `restart_kind() == DirectFreeKick`, point == the foul spot (use a `last_foul` debug event
   like `last_offside`).
5. Advantage: with `advantage_tendency = 1.0` strictly more advantages than with `0.0` on
   the same seeds (zero with tendency 0.0).
6. Sending off: force a red card via a `#[doc(hidden)] pub fn` test hook (e.g.
   `debug_send_off(team, slot)`); then simulate to full time: parked player never touches the
   ball (no contact events for it), appears outside the pitch, the defense plan has no panic,
   the team's remaining outfield players cover the pitch (mean x spread of the 9 > 0), and two
   runs with the same seed are identical.
7. Referee home bias: with `home_bias = 1.0` and home A, the away team has more fouls called
   against it than with `home_bias = 0.0` over seeds 1..=3 (deterministic, adjust
   `referee.json` coefficients if needed, not the test).

Acceptance:
- `verify fast fsim-core`, `verify full` pass; alloc test passes (no allocation in the tick)
- full-match time < 0.5 s; put fouls/cards for seed 1 in handoff notes
- Golden hashes update once at the end (behavior change), note it

Out of scope: penalty kicks and free-kick schemes/wall (m6-006), keeper red cards and
outfield-player-in-goal, substitutions to replace a carded player (m6-008), VAR, injuries,
viewer card icons, calibration to real foul counts (M8).
