//! Залипание (`REQ-M8-002`): цена укрывания сверх `shield_max_s` и безопасный выход пасом.

use fsim_core::config::{Config, ConfigError, DecisionConfig};
use fsim_core::decision::{explain, Candidate, Ctx, Kind};
use fsim_core::embedded;
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::value::Xt;
use glam::Vec2;
use std::path::Path;

const ME: usize = 6;
const OUTLET: usize = 9;

fn config_dir() -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config")
}

fn mates() -> [Vec2; 11] {
    let mut p = [Vec2::ZERO; 11];
    // Остальные партнёры вплотную к владельцу: их пасы на этапе 0 не строятся.
    for (j, v) in p.iter_mut().enumerate() {
        *v = Vec2::new(60.0 + 0.1 * j as f32, 33.2);
    }
    // Владелец на бровке, свободный латеральный партнёр в 13 м назад-в центр.
    p[ME] = Vec2::new(60.0, 33.0);
    p[OUTLET] = Vec2::new(60.0, 20.0);
    p
}

fn opps() -> [Vec2; 11] {
    let mut o = [Vec2::ZERO; 11];
    for (j, v) in o.iter_mut().enumerate() {
        *v = Vec2::new(20.0 + 0.1 * j as f32, -30.0);
    }
    // Впереди по бровке и в коридорах вперёд — перекрыто.
    o[0] = Vec2::new(66.0, 33.0);
    o[1] = Vec2::new(67.0, 30.0);
    o[2] = Vec2::new(67.0, 36.0);
    o
}

fn chosen(held_s: f32) -> Candidate {
    let c = embedded::config().unwrap();
    let style = &c.styles["balanced"];
    let team = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let opp = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let xt = Xt::new(
        c.xt.clone(),
        c.physics.pitch.length_m,
        c.physics.pitch.width_m,
    );
    let (pos, opp_pos, zero) = (mates(), opps(), [Vec2::ZERO; 11]);
    let ctx = Ctx {
        cfg: &c.decision,
        phys: &c.physics,
        xt: &xt,
        me: ME,
        mates_pos: &pos,
        mates_vel: &zero,
        opp_pos: &opp_pos,
        opp_vel: &zero,
        team: &team,
        opp: &opp,
        held_s,
    };
    explain(&ctx)
        .into_iter()
        .map(|(c, _)| c)
        .max_by(|a, b| a.u.partial_cmp(&b.u).unwrap())
        .expect("кандидаты не построены")
}

#[test]
fn long_hold_leaves_shield_for_pass_or_dribble() {
    let early = chosen(0.5);
    assert_eq!(early.kind, Kind::Shield, "рано укрывание ещё выгодно");
    let late = chosen(6.0);
    assert!(
        late.kind.is_pass() || late.kind == Kind::Dribble,
        "при затянувшемся владении выбран {:?}",
        late.kind
    );
}

fn decision_json() -> String {
    std::fs::read_to_string(config_dir().join("decision.json")).unwrap()
}

#[test]
fn range_checks_reject_bad_escape_params() {
    for (from, to) in [
        ("\"shield_max_s\": 2.5", "\"shield_max_s\": 0.5"),
        ("\"shield_max_s\": 2.5", "\"shield_max_s\": 9.0"),
        (
            "\"shield_overstay_per_s\": 0.15",
            "\"shield_overstay_per_s\": -0.1",
        ),
        (
            "\"shield_overstay_per_s\": 0.15",
            "\"shield_overstay_per_s\": 1.5",
        ),
        ("\"escape_min_p\": 0.55", "\"escape_min_p\": 0.2"),
        ("\"escape_min_p\": 0.55", "\"escape_min_p\": 0.95"),
    ] {
        let bad = decision_json().replace(from, to);
        assert!(
            matches!(
                DecisionConfig::from_json(&bad),
                Err(ConfigError::Range { .. })
            ),
            "значение {to} не отклонено"
        );
    }
}

fn new_match(c: &Config, seed: u64) -> LiveMatch<NoopSink> {
    let q = c.sandbox.uniform_attr;
    let style = &c.styles["balanced"];
    let team = || TeamSetup::uniform(c, "4-3-3", style, q).unwrap();
    LiveMatch::new(seed, c, [team(), team()], NoopSink)
}

#[test]
fn stuck_ball_short_over_thirty_minutes() {
    let c = embedded::config().unwrap();
    let hz = c.physics.time.tick_hz;
    for seed in 1..=4 {
        let mut m = new_match(&c, seed);
        for _ in 0..(30 * 60 * hz) {
            m.step();
        }
        assert!(
            m.stats.max_stuck_s <= 12.0,
            "seed {seed}: мяч у границы {:.1} с",
            m.stats.max_stuck_s
        );
    }
}
