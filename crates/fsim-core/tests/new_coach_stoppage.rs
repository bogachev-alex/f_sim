//! Тренер использует каждую остановку (`REQ-M6-008`): отстающая команда делает замену на
//! первой же, а не только если мяч вне игры ровно в момент периодической оценки.

use fsim_core::attrs::ATTR_COUNT;
use fsim_core::coach::CoachMode;
use fsim_core::config::Config;
use fsim_core::data::{Foot, PlayerData, Position, Squad, POSITION_COUNT};
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;

/// Стартовый состав 4-3-3 и один запасной нападающий.
const PLAYERS: [(Position, &str); 12] = [
    (Position::GK, "classic_keeper"),
    (Position::FB, "overlapping_fb"),
    (Position::CB, "ball_playing_cb"),
    (Position::CB, "stopper_cb"),
    (Position::FB, "overlapping_fb"),
    (Position::CM, "box_to_box"),
    (Position::DM, "anchor_dm"),
    (Position::CM, "mezzala"),
    (Position::W, "classic_winger"),
    (Position::ST, "line_striker"),
    (Position::W, "inverted_winger"),
    (Position::ST, "target_man"),
];

fn team(c: &Config) -> TeamSetup {
    let players = PLAYERS
        .iter()
        .enumerate()
        .map(|(i, &(position, role))| PlayerData {
            name: format!("p{i}"),
            attrs: vec![0.55; ATTR_COUNT],
            height_cm: 180.0,
            weight_kg: 74.0,
            preferred_foot: Foot::R,
            weak_foot: 0.5,
            position_ratings: vec![0.6; POSITION_COUNT],
            position,
            role: role.into(),
        })
        .collect();
    let squad = Squad {
        name: "тест".into(),
        formation: "4-3-3".into(),
        quality: 0.55,
        players,
    };
    TeamSetup::from_squad(c, &squad, c.styles.get("positional").unwrap()).unwrap()
}

#[test]
fn trailing_team_subs_at_the_first_stoppage() {
    let c = embedded::config().unwrap();
    for seed in 1..=6u64 {
        let mut m = LiveMatch::new(seed, &c, [team(&c), team(&c)], NoopSink);
        m.set_coach(CoachMode::On);
        while matches!(m.state, BallState::Dead { .. }) {
            m.step();
        }
        // Мяч в игре; команда 1 безнадёжно отстаёт, порог `trail_minute` уже пройден.
        m.debug_set_score([50, 0]);
        m.debug_set_minute(c.coach.trail_minute + 1.0);
        while !matches!(m.state, BallState::Dead { .. }) {
            m.step();
            assert!(!m.is_finished(), "seed {seed}: ни одной остановки");
        }
        assert_eq!(m.stats.subs[1], 1, "seed {seed}: остановка пропущена");
    }
}
