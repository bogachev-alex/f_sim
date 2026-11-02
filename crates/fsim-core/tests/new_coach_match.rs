//! Тренер в полном матче (`REQ-M6-008`): выключенный режим не меняет хэш, включённый
//! делает замены и сдвигает стиль по счёту.

use fsim_core::attrs::ATTR_COUNT;
use fsim_core::coach::CoachMode;
use fsim_core::config::Config;
use fsim_core::data::{Foot, PlayerData, Position, Squad, POSITION_COUNT};
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;

const STARTERS: [(Position, &str); 11] = [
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
];

const BENCH: [(Position, &str); 7] = [
    (Position::GK, "classic_keeper"),
    (Position::CB, "stopper_cb"),
    (Position::FB, "overlapping_fb"),
    (Position::CM, "box_to_box"),
    (Position::AM, "attacking_mid"),
    (Position::W, "classic_winger"),
    (Position::ST, "target_man"),
];

fn player(pos: Position, role: &str, i: usize) -> PlayerData {
    let v = 0.5 + 0.008 * i as f32;
    PlayerData {
        name: format!("p{i}"),
        attrs: vec![v; ATTR_COUNT],
        height_cm: 178.0 + (i % 5) as f32,
        weight_kg: 74.0,
        preferred_foot: Foot::R,
        weak_foot: 0.5,
        position_ratings: vec![0.6; POSITION_COUNT],
        position: pos,
        role: role.into(),
    }
}

fn squad(with_bench: bool) -> Squad {
    let mut players: Vec<PlayerData> = STARTERS
        .iter()
        .enumerate()
        .map(|(i, &(p, r))| player(p, r, i))
        .collect();
    if with_bench {
        players.extend(
            BENCH
                .iter()
                .enumerate()
                .map(|(i, &(p, r))| player(p, r, STARTERS.len() + i)),
        );
    }
    Squad {
        name: "тест".into(),
        formation: "4-3-3".into(),
        quality: 0.55,
        players,
    }
}

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn teams(c: &Config, with_bench: bool) -> [TeamSetup; 2] {
    let style = c.styles.get("positional").unwrap();
    let sq = squad(with_bench);
    let a = TeamSetup::from_squad(c, &sq, style).unwrap();
    let b = TeamSetup::from_squad(c, &sq, style).unwrap();
    [a, b]
}

#[test]
fn coach_off_is_bit_identical_and_benched_bench_is_inert() {
    let c = cfg();
    let mut with = LiveMatch::new(7, &c, teams(&c, true), NoopSink);
    let mut without = LiveMatch::new(7, &c, teams(&c, false), NoopSink);
    with.run(3_000);
    without.run(3_000);
    assert_eq!(with.state_hash(), without.state_hash());
    assert_eq!(with.stats.subs, [0, 0]);
    assert_eq!(with.stats.style_shifts, [0, 0]);
    assert_eq!(with.stats.halftime_applied, [false, false]);
    assert!(!with.team(0).bench.is_empty());
    assert!(without.team(0).bench.is_empty());
}

#[test]
fn full_match_with_coach_gets_legal_subs() {
    let c = cfg();
    let cc = &c.coach;
    for seed in 1..=4u64 {
        let mut m = LiveMatch::new(seed, &c, teams(&c, true), NoopSink);
        m.set_coach(CoachMode::On);
        m.run_full();
        for k in 0..2 {
            let n = m.stats.subs[k];
            assert!(n >= 1, "seed {seed} команда {k}: замен нет");
            assert!(n <= cc.max_subs, "seed {seed} команда {k}: замен {n}");
            assert!(m.stats.sub_log[k].len() >= n as usize);
            let mut seen = [false; 7];
            for &(minute, slot, bench) in m.stats.sub_log[k].iter().take(n as usize) {
                assert!(slot > 0, "вратарь заменён");
                assert!(
                    (bench as usize) < 7 && !seen[bench as usize],
                    "запасной дважды"
                );
                seen[bench as usize] = true;
                assert!(minute <= 120);
            }
            assert!(m.stats.halftime_applied[k]);
        }
        if seed == 1 {
            let mut again = LiveMatch::new(seed, &c, teams(&c, true), NoopSink);
            again.set_coach(CoachMode::On);
            again.run_full();
            assert_eq!(m.state_hash(), again.state_hash(), "повтор детерминирован");
        }
    }
}

#[test]
fn subs_happen_only_on_dead_ball() {
    let c = cfg();
    let mut m = LiveMatch::new(2, &c, teams(&c, true), NoopSink);
    m.set_coach(CoachMode::On);
    let mut prev = m.stats.subs;
    let mut total = 0u32;
    while !m.is_finished() {
        m.step();
        if m.stats.subs != prev {
            assert!(
                matches!(m.state, BallState::Dead { .. }),
                "замена в ходе игры"
            );
            total += 1;
            prev = m.stats.subs;
        }
    }
    assert!(total >= 1, "за матч без замен");
}

#[test]
fn trailing_team_gets_forward_and_more_directness() {
    let c = cfg();
    let base = c.styles.get("positional").unwrap().directness;
    let mut m = LiveMatch::new(3, &c, teams(&c, true), NoopSink);
    m.set_coach(CoachMode::On);
    m.debug_set_score([1, 0]);
    m.debug_set_minute(66.0);
    m.debug_coach_eval();
    assert_eq!(m.stats.subs[1], 1, "отстающая команда делает замену");
    assert_eq!(m.stats.subs[0], 0, "у лидера порог ещё не наступил");
    let (_, slot, bench) = m.stats.sub_log[1][0];
    assert!(slot > 0 && slot < 11);
    assert!(bench >= 5, "выходит нападающий (W или ST)");
    assert!(
        m.team(1).style.directness > base,
        "прямота отстающей выросла"
    );
}
