//! Структура матча (`REQ-M6-002`): таймы, перерыв, добавленное время и конец матча.

use fsim_core::clock::{MatchClock, Phase};
use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::world::PLAYERS;

fn fresh(seed: u64, c: &Config) -> LiveMatch<NoopSink> {
    let q = c.sandbox.uniform_attr;
    let team = |style: &str| TeamSetup::uniform(c, "4-3-3", &c.styles[style], q).unwrap();
    LiveMatch::new(seed, c, [team("positional"), team("gegenpress")], NoopSink)
}

#[test]
fn added_time_is_clamped_stoppage_minutes() {
    let c = embedded::config().unwrap();
    let m = &c.match_rules;
    let hz = c.physics.time.tick_hz;
    for (stoppage_s, want_min) in [
        (0u32, 1u32),
        (10, 1),
        (120, 1),
        (600, 5),
        (1200, 6),
        (99_999, 6),
    ] {
        let mut clock = MatchClock::new(hz * 45 * 60);
        clock.accumulate(stoppage_s * hz);
        assert_eq!(
            clock.added_time_s(m, hz),
            want_min * 60,
            "остановки {stoppage_s} с"
        );
    }
}

#[test]
fn half_waits_for_dead_or_loose_but_not_past_hard_stop() {
    let clock = MatchClock::new(100);
    assert!(!clock.should_end_half(99, true, 20), "до конца тайма");
    assert!(
        !clock.should_end_half(100, false, 20),
        "живой мяч сразу после конца"
    );
    assert!(
        clock.should_end_half(100, true, 20),
        "мёртвый мяч после конца"
    );
    assert!(
        clock.should_end_half(101, true, 20),
        "ничей мяч после конца"
    );
    assert!(
        !clock.should_end_half(119, false, 20),
        "живой мяч до жёсткого стопа"
    );
    assert!(
        clock.should_end_half(120, false, 20),
        "жёсткий стоп с живым мячом"
    );
}

#[test]
fn full_match_finishes_and_step_stops() {
    let c = embedded::config().unwrap();
    let mut m = fresh(1, &c);
    m.run_full();
    assert_eq!(m.phase(), Phase::Finished);
    let hz = c.physics.time.tick_hz as u64;
    let half = c.physics.time.half_minutes as u64;
    let add_max = c.match_rules.added_max_minutes as u64;
    let low = 2 * half * 60 * hz;
    let high = (2 * half + 2 * add_max + 1) * 60 * hz;
    let ticks = m.world.tick as u64;
    assert!(
        ticks >= low && ticks <= high,
        "тиков {ticks} вне [{low}, {high}]"
    );
    let (lo, hi) = (
        c.match_rules.added_min_minutes,
        c.match_rules.added_max_minutes,
    );
    for k in 0..2 {
        let minutes = m.stats.added_time_s[k] / 60;
        assert!(minutes >= lo && minutes <= hi, "добавлено {minutes} мин");
    }
    let frozen = (m.world.tick, m.state_hash(), m.state);
    m.step();
    assert_eq!((m.world.tick, m.state_hash(), m.state), frozen);
}

#[test]
fn second_half_kicks_off_opposite_and_goals_never_drop() {
    let c = embedded::config().unwrap();
    let mut m = fresh(2, &c);
    let first = m.clock().kicked_off_first;
    let mut goals_before = m.stats.goals;
    while m.phase() == Phase::FirstHalf {
        goals_before = m.stats.goals;
        m.step();
    }
    assert_eq!(m.phase(), Phase::SecondHalf, "перерыв не наступил");
    let BallState::Dead { team, .. } = m.state else {
        panic!("после перерыва мяч не мёртв: {:?}", m.state);
    };
    assert_ne!(team, first, "второй тайм разыграла та же команда");
    for (now, before) in m.stats.goals.iter().zip(goals_before.iter()) {
        assert!(now >= before, "счёт уменьшился на перерыве");
    }
}

#[test]
fn halftime_recovers_and_resets_formation() {
    let c = embedded::config().unwrap();
    let mut m = fresh(3, &c);
    let mut fatigue_before = m.dynamics().mean_outfield_fatigue(0);
    while m.phase() == Phase::FirstHalf {
        fatigue_before = m.dynamics().mean_outfield_fatigue(0);
        m.step();
    }
    assert_eq!(m.phase(), Phase::SecondHalf);
    let fatigue_after = m.dynamics().mean_outfield_fatigue(0);
    assert!(
        fatigue_after < fatigue_before,
        "усталость {fatigue_after} не ниже {fatigue_before}"
    );
    for n in 0..PLAYERS {
        assert_eq!(
            m.world.players.pos_x[n], m.world.players.anchor_x[n],
            "x {n}"
        );
        assert_eq!(
            m.world.players.pos_y[n], m.world.players.anchor_y[n],
            "y {n}"
        );
    }
}

#[test]
fn full_match_is_deterministic() {
    let c = embedded::config().unwrap();
    let mut a = fresh(7, &c);
    let mut b = fresh(7, &c);
    a.run_full();
    b.run_full();
    assert_eq!(a.stats, b.stats);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.clock(), b.clock());
}
