//! Судья (`REQ-M6-005`): фол, вызов, преимущество, карточки и удаление.

use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::referee::{self, CardKind, FoulTerms};
use fsim_core::rules;
use glam::Vec2;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn terms() -> FoulTerms {
    FoulTerms {
        aggression: 0.6,
        temperament: 0.6,
        from_behind: 0.0,
        fatigue: 0.0,
        lost: 0.0,
        tackle: 0.6,
    }
}

#[test]
fn foul_probability_rises_with_risk_factors_and_falls_with_skill() {
    let c = cfg();
    let r = &c.referee;
    let base = referee::foul_probability(r, &terms());
    for f in [
        |t: &mut FoulTerms| t.aggression += 0.3,
        |t: &mut FoulTerms| t.temperament += 0.3,
        |t: &mut FoulTerms| t.from_behind = 1.0,
        |t: &mut FoulTerms| t.fatigue = 0.8,
        |t: &mut FoulTerms| t.lost = 1.0,
    ] {
        let mut t = terms();
        f(&mut t);
        assert!(referee::foul_probability(r, &t) > base);
    }
    let mut t = terms();
    t.tackle += 0.3;
    assert!(referee::foul_probability(r, &t) < base);
}

#[test]
fn from_behind_uses_heading_and_facing() {
    // Владелец бежит в +x, защитник — позади него.
    assert_eq!(
        referee::from_behind(
            Vec2::new(4.0, 0.0),
            0.0,
            Vec2::ZERO,
            Vec2::new(-1.0, 0.0),
            100.0,
        ),
        1.0
    );
    // Защитник впереди — не сзади.
    assert_eq!(
        referee::from_behind(
            Vec2::new(4.0, 0.0),
            0.0,
            Vec2::ZERO,
            Vec2::new(1.0, 0.0),
            100.0,
        ),
        0.0
    );
    // Стоящий владелец смотрит по взгляду: защитник сзади относительно взгляда.
    assert_eq!(
        referee::from_behind(
            Vec2::ZERO,
            core::f32::consts::PI,
            Vec2::ZERO,
            Vec2::new(1.0, 0.0),
            100.0,
        ),
        1.0
    );
}

#[test]
fn cards_follow_severity_strictness_and_second_yellow() {
    let c = cfg();
    let r = &c.referee;
    let mild = 1.0;
    assert_eq!(referee::classify_card(r, mild, 0.1, false, false), None);
    assert_eq!(
        referee::classify_card(r, mild + 0.3, 0.9, false, false),
        Some(CardKind::Yellow)
    );
    assert_eq!(
        referee::classify_card(r, mild + 0.3, 0.9, true, false),
        Some(CardKind::SecondYellow)
    );
    let count = |strict: f32| {
        (0..=10)
            .filter(|i| {
                referee::classify_card(r, 0.5 + 0.1 * *i as f32, strict, false, false)
                    == Some(CardKind::Yellow)
            })
            .count()
    };
    assert!(count(0.9) > count(0.1));
    // Прямая красная — только при очень большой тяжести.
    assert_eq!(
        referee::classify_card(r, 9.0, 0.5, false, false),
        Some(CardKind::RedDirect)
    );
    // Вратаря не удаляют: даже вторая жёлтая и огромная тяжесть — только жёлтая.
    assert_eq!(
        referee::classify_card(r, 9.0, 0.9, true, true),
        Some(CardKind::Yellow)
    );
}

#[test]
fn call_probability_neutral_and_home_biased() {
    let c = cfg();
    let r = &c.referee;
    let neutral = referee::call_probability(r, 0.5, 0.5, Some(0), 1);
    assert_eq!(neutral, referee::call_probability(r, 0.5, 0.5, None, 1));
    assert!(referee::call_probability(r, 0.5, 1.0, Some(0), 1) > neutral);
    assert!(referee::call_probability(r, 0.5, 0.0, Some(0), 1) < neutral);
    // Хозяева при смещённом судье получают не меньше выгоды, чем гости.
    assert!(
        referee::call_probability(r, 0.5, 1.0, Some(0), 1)
            > referee::call_probability(r, 0.5, 1.0, Some(0), 0)
    );
}

#[test]
fn offside_and_helpers_ignore_parked_players() {
    let opp = [
        Vec2::new(10.0, 0.0),
        Vec2::new(30.0, 0.0),
        rules::parked_point(1),
    ];
    assert_eq!(rules::offside_line(&opp, 12.0, 0.0), 12.0);
    assert!(rules::is_parked(rules::parked_point(0)));
    assert!(!rules::is_parked(Vec2::new(0.0, 34.0)));
}
