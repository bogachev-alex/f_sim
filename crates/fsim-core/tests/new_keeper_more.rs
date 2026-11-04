//! Вратарь (`REQ-M6-007`): решение о выходе, один-на-один, удары от ворот и владение
//! мячом в штрафной.

use fsim_core::config::{Config, KeeperRush};
use fsim_core::embedded;
use fsim_core::keeper;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::setpieces::{self, PitchDims, SLOTS};
use fsim_core::sink::NoopSink;
use glam::Vec2;

fn team(c: &Config, style: &str) -> TeamSetup {
    TeamSetup::uniform(c, "4-3-3", &c.styles[style], c.sandbox.uniform_attr).unwrap()
}

fn team_with_rush(c: &Config, style: &str, gk_rush: f32) -> TeamSetup {
    let mut t = team(c, style);
    t.skills[0].gk_rush = gk_rush;
    t
}

fn pitch(c: &Config) -> PitchDims {
    PitchDims {
        length_m: c.physics.pitch.length_m,
        width_m: c.physics.pitch.width_m,
    }
}

/// Прострел за спину обороне: нападающий у штрафной, мяч катится к воротам.
fn through_ball(c: &Config, seed: u64, gk_rush: f32) -> LiveMatch<NoopSink> {
    let mut m = LiveMatch::new(
        seed,
        c,
        [
            team_with_rush(c, "positional", gk_rush),
            team(c, "gegenpress"),
        ],
        NoopSink,
    );
    m.run(50);
    let half = c.physics.pitch.length_m * 0.5;
    let attacker = Vec2::new(16.0 - half, 0.0);
    let ball = Vec2::new(10.0 - half, 0.0);
    m.debug_place_through_ball(1, 9, attacker, ball, Vec2::new(-6.0, 0.0));
    m.run(60);
    m
}

fn rush_wins(c: &Config, gk_rush: f32) -> u32 {
    (1..=100u64)
        .map(|seed| through_ball(c, seed, gk_rush).stats.keeper_rush_wins[0])
        .sum()
}

#[test]
fn rush_decision_is_monotone_and_respects_closer_defender() {
    let c = embedded::config().unwrap();
    let cfg: &KeeperRush = &c.keeper.rush;
    let input = |dt: f32, closer: bool| keeper::rush::RushInput {
        t_gk: 1.0,
        t_att: 1.0 + dt,
        defender_closer: closer,
        gk_rush: 0.6,
        roll: 0.2,
    };
    let mut prev = false;
    for dt in [0.0, 0.1, 0.2, 0.4, 0.8, 1.6] {
        let yes = keeper::rush::should_rush(input(dt, false), cfg);
        assert!(yes || !prev, "решение пропало при росте преимущества {dt}");
        prev = yes;
    }
    assert!(prev, "при явном преимуществе вратарь должен выйти");
    for dt in [0.0, 0.2, 0.5, 1.0, 2.0] {
        assert!(
            !keeper::rush::should_rush(input(dt, true), cfg),
            "выход при более близком защитнике, dt {dt}"
        );
    }
}

#[test]
fn through_ball_rush_rate_and_skill() {
    let c = embedded::config().unwrap();
    let default = team(&c, "positional").skills[0].gk_rush;
    let rate = rush_wins(&c, default) as f32 / 100.0;
    assert!(
        (0.20..=0.80).contains(&rate),
        "доля выигранных выходов {rate:.2}"
    );
    let low = rush_wins(&c, 0.2);
    let high = rush_wins(&c, 0.9);
    assert!(
        high > low,
        "gk_rush 0.9 выиграл {high}, gk_rush 0.2 — {low}"
    );
}

fn goal_kick_long_share(c: &Config, style: &str) -> f32 {
    let (mut short, mut long) = (0u32, 0u32);
    for seed in 1..=4u64 {
        let mut m = LiveMatch::new(seed, c, [team(c, style), team(c, style)], NoopSink);
        m.run_full();
        short += m.stats.goal_kicks_short.iter().sum::<u32>();
        long += m.stats.goal_kicks_long.iter().sum::<u32>();
    }
    long as f32 / (short + long).max(1) as f32
}

#[test]
fn goal_kick_style_spread_is_deterministic() {
    let c = embedded::config().unwrap();
    let patient = goal_kick_long_share(&c, "positional");
    let middle = goal_kick_long_share(&c, "gegenpress");
    let direct = goal_kick_long_share(&c, "direct_long_ball");
    assert!(
        direct - patient >= 0.15,
        "длинные удары от ворот: positional {patient:.2}, gegenpress {middle:.2}, direct {direct:.2}"
    );
    let again = goal_kick_long_share(&c, "direct_long_ball");
    assert_eq!(direct, again, "доля длинных ударов не воспроизводится");
}

#[test]
fn keeper_holds_ball_inside_own_penalty_area() {
    let c = embedded::config().unwrap();
    let p = pitch(&c);
    for seed in 1..=3u64 {
        let mut m = LiveMatch::new(
            seed,
            &c,
            [team(&c, "positional"), team(&c, "gegenpress")],
            NoopSink,
        );
        while !m.is_finished() {
            m.step();
            if let BallState::Carried { team: 0, slot: 0 } = m.state {
                let pos = Vec2::new(m.world.players.pos_x[0], m.world.players.pos_y[0]);
                // Выход за мячом (rush) разрешён до `rush.range_m` от линии ворот; руки/ноги не
                // различаются, поэтому вне штрафной проверяем только дальность выхода.
                let out_m = pos.x + p.length_m * 0.5;
                assert!(
                    setpieces::in_penalty_area(pos, 0, p) || out_m <= c.keeper.rush.range_m,
                    "seed {seed}: вратарь с мячом вне штрафной: {pos:?}"
                );
            }
            if let BallState::Carried { team: 1, slot: 0 } = m.state {
                let n = SLOTS;
                let pos = Vec2::new(m.world.players.pos_x[n], m.world.players.pos_y[n]);
                let out_m = p.length_m * 0.5 - pos.x;
                assert!(
                    setpieces::in_penalty_area(pos, 1, p) || out_m <= c.keeper.rush.range_m,
                    "seed {seed}: вратарь гостей с мячом вне штрафной: {pos:?}"
                );
            }
        }
    }
}
