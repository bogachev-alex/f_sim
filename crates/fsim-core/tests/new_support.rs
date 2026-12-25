//! Открывание партнёров под владельца мяча (`REQ-M8-002`): конфиг, якоря, поведение матча.

use fsim_core::config::{Config, ConfigError, PositioningConfig};
use fsim_core::data::STARTERS;
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::anchors::{compute_with_support, Pitch, ShapeInput};
use fsim_core::positioning::support::SupportInput;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use glam::Vec2;
use std::path::Path;

const CARRIER: usize = 6;
const SLOTS: usize = STARTERS;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn positioning_json() -> String {
    let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/positioning.json");
    std::fs::read_to_string(p).unwrap()
}

#[test]
fn range_checks_reject_bad_support_params() {
    let a = &cfg().positioning.attack;
    for (from, to) in [
        (
            format!("\"support_count\": {}", a.support_count),
            "\"support_count\": 6".to_string(),
        ),
        (
            format!("\"support_dist_m\": {:?}", a.support_dist_m),
            "\"support_dist_m\": 7.0".to_string(),
        ),
        (
            format!("\"support_dist_m\": {:?}", a.support_dist_m),
            "\"support_dist_m\": 26.0".to_string(),
        ),
        (
            format!("\"support_back_m\": {:?}", a.support_back_m),
            "\"support_back_m\": -1.0".to_string(),
        ),
        (
            format!("\"support_weight\": {:?}", a.support_weight),
            "\"support_weight\": 1.5".to_string(),
        ),
        (
            format!("\"support_spread_deg\": {:?}", a.support_spread_deg),
            "\"support_spread_deg\": 5.0".to_string(),
        ),
        (
            format!("\"support_spread_deg\": {:?}", a.support_spread_deg),
            "\"support_spread_deg\": 95.0".to_string(),
        ),
    ] {
        let bad = positioning_json().replace(&from, &to);
        assert!(
            matches!(
                PositioningConfig::from_json(&bad),
                Err(ConfigError::Range { .. })
            ),
            "значение {to} не отклонено"
        );
    }
}

/// Сцена атаки: владелец в центре, партнёры на якорях формы, соперники впереди.
fn scene(c: &Config) -> (TeamSetup, [Vec2; SLOTS], [Vec2; SLOTS]) {
    let team =
        TeamSetup::uniform(c, "4-3-3", &c.styles["balanced"], c.sandbox.uniform_attr).unwrap();
    let ball = Vec2::new(c.physics.pitch.length_m * 0.6, 0.0);
    let mut mates = [Vec2::ZERO; SLOTS];
    let pitch = Pitch {
        length: c.physics.pitch.length_m,
        width: c.physics.pitch.width_m,
    };
    fsim_core::positioning::anchors::compute(
        &team,
        &c.positioning,
        pitch,
        ShapeInput {
            ball,
            attack_w: 1.0,
        },
        &[0.0; SLOTS],
        &mut mates,
    );
    mates[CARRIER] = ball;
    // Соперники широкой стеной между владельцем и чужими воротами.
    let mut opps = [Vec2::ZERO; SLOTS];
    for (i, o) in opps.iter_mut().enumerate() {
        *o = Vec2::new(ball.x + 12.0, -25.0 + i as f32 * 5.0);
    }
    (team, mates, opps)
}

#[test]
fn supporters_offer_themselves_closer_to_the_carrier() {
    let c = cfg();
    let (team, mates, opps) = scene(&c);
    let pitch = Pitch {
        length: c.physics.pitch.length_m,
        width: c.physics.pitch.width_m,
    };
    let ball = mates[CARRIER];
    let input = ShapeInput {
        ball,
        attack_w: 1.0,
    };
    let support = SupportInput {
        carrier: Some(CARRIER),
        mates: &mates,
        opps: &opps,
    };
    let mut with = [Vec2::ZERO; SLOTS];
    compute_with_support(
        &team,
        &c.positioning,
        pitch,
        input,
        &[0.0; SLOTS],
        &support,
        &mut with,
    );
    let mut no = cfg();
    no.positioning.attack.support_weight = 0.0;
    let mut without = [Vec2::ZERO; SLOTS];
    compute_with_support(
        &team,
        &no.positioning,
        pitch,
        input,
        &[0.0; SLOTS],
        &support,
        &mut without,
    );
    let closer = (1..SLOTS)
        .filter(|&i| i != CARRIER && with[i].distance(ball) < without[i].distance(ball) - 0.01)
        .count();
    assert!(
        closer >= c.positioning.attack.support_count as usize,
        "открылись только {closer} партнёров"
    );
    let half_w = c.physics.pitch.width_m * 0.5;
    for a in with {
        assert!(
            a.x >= 0.0 && a.x <= c.physics.pitch.length_m && a.y.abs() <= half_w,
            "якорь за полем: {a}"
        );
    }
    for i in 1..SLOTS {
        for j in (i + 1)..SLOTS {
            assert!(with[i].distance(with[j]) > 0.5, "якоря {i} и {j} совпали");
        }
    }
}

fn new_match(c: &Config, seed: u64) -> LiveMatch<NoopSink> {
    let q = c.sandbox.uniform_attr;
    let style = &c.styles["balanced"];
    let team = || TeamSetup::uniform(c, "4-3-3", style, q).unwrap();
    LiveMatch::new(seed, c, [team(), team()], NoopSink)
}

#[test]
fn more_teammates_offer_themselves_around_the_carrier() {
    let c = cfg();
    let hz = c.physics.time.tick_hz as u64;
    let period = 2 * hz;
    for seed in 1..=2 {
        let mut m = new_match(&c, seed);
        let (mut sum, mut samples) = (0.0f32, 0u32);
        for tick in 0..(30 * 60 * hz) {
            m.step();
            if tick % period != 0 {
                continue;
            }
            let BallState::Carried { team, slot } = m.state else {
                continue;
            };
            if slot == 0 {
                continue;
            }
            let carrier = team as usize * SLOTS + slot as usize;
            let cp = Vec2::new(
                m.world.players.pos_x[carrier],
                m.world.players.pos_y[carrier],
            );
            let mut n = 0;
            for i in 1..SLOTS {
                if i == slot as usize {
                    continue;
                }
                let n_p = team as usize * SLOTS + i;
                let p = Vec2::new(m.world.players.pos_x[n_p], m.world.players.pos_y[n_p]);
                if p.distance(cp) <= 15.0 {
                    n += 1;
                }
            }
            sum += n as f32;
            samples += 1;
        }
        let mean = sum / samples.max(1) as f32;
        assert!(
            mean >= 2.4,
            "seed {seed}: партнёров рядом с владельцем {mean:.2}, сэмплов {samples}"
        );
    }
}
