//! Рывки без мяча (`REQ-M5-003`): контроль офсайда, веса роли и частота в матче.

use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::intent::Attack;
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::runs::{self, RunKind, RunsInput, TeamRuns};
use fsim_core::sink::NoopSink;
use fsim_core::team_play::SLOTS;
use glam::Vec2;

const STRIKER: usize = 9;
const CARRIER: usize = 7;
const LINE: f32 = 50.0;

fn teams(cfg: &Config) -> [TeamSetup; 2] {
    let attacking = cfg.styles.get("gegenpress").unwrap();
    let defending = cfg.styles.get("positional").unwrap();
    [
        TeamSetup::uniform(cfg, "4-3-3", attacking, cfg.sandbox.uniform_attr).unwrap(),
        TeamSetup::uniform(cfg, "4-3-3", defending, cfg.sandbox.uniform_attr).unwrap(),
    ]
}

/// Позиции в системе команды: владелец в центре, нападающий у линии, защитники соперника.
fn positions(striker_x: f32) -> ([Vec2; SLOTS], [Vec2; SLOTS]) {
    let mut mates = [Vec2::ZERO; SLOTS];
    for (i, m) in mates.iter_mut().enumerate() {
        *m = Vec2::new(15.0 + i as f32 * 3.0, (i as f32 - 5.0) * 4.0);
    }
    mates[0] = Vec2::new(0.0, 0.0);
    mates[CARRIER] = Vec2::new(30.0, 0.0);
    mates[STRIKER] = Vec2::new(striker_x, 1.0);
    let mut opp = [Vec2::ZERO; SLOTS];
    for (i, o) in opp.iter_mut().enumerate() {
        *o = Vec2::new(LINE, -14.0 + i as f32 * 3.0);
    }
    opp[0] = Vec2::new(60.0, 0.0);
    (mates, opp)
}

fn consider<'a>(
    cfg: &'a Config,
    team: &'a TeamSetup,
    mates: &'a [Vec2; SLOTS],
    opp: &'a [Vec2; SLOTS],
    runs_state: &mut TeamRuns,
) -> [u32; 3] {
    let inp = RunsInput {
        cfg: &cfg.decision.runs,
        team,
        carrier: CARRIER,
        mates,
        opp,
        opp_offside_x: LINE,
        width_m: cfg.physics.pitch.width_m,
        intent: Attack::ProgressCentre,
        tick: 100,
        hz: cfg.physics.time.tick_hz,
    };
    runs::consider(runs_state, &inp)
}

#[test]
fn behind_run_starts_onside_and_stays_within_overshoot() {
    let cfg = embedded::config().unwrap();
    let [team, _] = teams(&cfg);
    let (mates, opp) = positions(LINE - 2.0);
    let mut state = TeamRuns::default();
    let started = consider(&cfg, &team, &mates, &opp, &mut state);
    assert!(started[RunKind::Behind.index()] >= 1);
    let run = state
        .active
        .iter()
        .flatten()
        .find(|r| r.slot as usize == STRIKER && r.kind == RunKind::Behind)
        .expect("рывок за спину нападающего");
    assert!(run.target.x >= LINE);
    assert!(run.target.x <= LINE + cfg.decision.runs.behind_overshoot_m + 1e-4);
}

#[test]
fn offside_striker_does_not_run_behind() {
    let cfg = embedded::config().unwrap();
    let [team, _] = teams(&cfg);
    let (mates, opp) = positions(LINE + 4.0);
    let mut state = TeamRuns::default();
    let _ = consider(&cfg, &team, &mates, &opp, &mut state);
    assert!(!state
        .active
        .iter()
        .flatten()
        .any(|r| r.slot as usize == STRIKER && r.kind == RunKind::Behind));
}

#[test]
fn zero_role_bias_disables_behind_run() {
    let cfg = embedded::config().unwrap();
    let [mut team, _] = teams(&cfg);
    team.run_bias[STRIKER][RunKind::Behind.index()] = 0.0;
    let (mates, opp) = positions(LINE - 2.0);
    let mut state = TeamRuns::default();
    let _ = consider(&cfg, &team, &mates, &opp, &mut state);
    assert!(!state
        .active
        .iter()
        .flatten()
        .any(|r| r.slot as usize == STRIKER && r.kind == RunKind::Behind));
}

fn match_stats(seed: u64, ticks: u32, cfg: &Config) -> (u64, fsim_core::live_match::MatchStats) {
    let teams = teams(cfg);
    let mut m = LiveMatch::new(seed, cfg, teams, NoopSink);
    m.run(ticks);
    (m.state_hash(), m.stats)
}

#[test]
fn twenty_minute_match_has_all_kinds_and_is_stable() {
    let cfg = embedded::config().unwrap();
    let hz = cfg.physics.time.tick_hz;
    let minutes = 20.0;
    let ticks = (minutes * 60.0 * hz as f32) as u32;
    let (hash_a, stats_a) = match_stats(7, ticks, &cfg);
    let (hash_b, stats_b) = match_stats(7, ticks, &cfg);
    println!(
        "runs = {:?}, received = {:?}",
        stats_a.runs_started, stats_a.runs_received
    );
    assert_eq!(hash_a, hash_b);
    assert_eq!(stats_a.runs_started, stats_b.runs_started);
    assert_eq!(stats_a.runs_received, stats_b.runs_received);
    for kind in 0..3 {
        assert!(
            stats_a.runs_started[0][kind] >= 1,
            "у прямолинейной и быстрой команды нет рывка вида {kind}"
        );
    }
    assert!(stats_a.runs_received[0] >= 1);
    for k in 0..2 {
        let total: u32 = stats_a.runs_started[k].iter().sum();
        let per_min = total as f32 / minutes;
        assert!(
            (0.3..=6.0).contains(&per_min),
            "рывков {} за {} мин: {:.2} в минуту",
            total,
            minutes,
            per_min
        );
    }
}
