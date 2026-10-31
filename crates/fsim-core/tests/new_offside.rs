//! Офсайд (`REQ-M6-004`): линия, оценка риска паса, наказание и статистика.

use fsim_core::config::Config;
use fsim_core::decision::{explain, Candidate, Ctx, Kind};
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rules::{self, RestartKind};
use fsim_core::sink::NoopSink;
use fsim_core::value::Xt;
use glam::Vec2;

const ME: usize = 6;
const TARGET: usize = 9;

fn fresh(seed: u64, c: &Config) -> LiveMatch<NoopSink> {
    let q = c.sandbox.uniform_attr;
    let team = |style: &str| TeamSetup::uniform(c, "4-3-3", &c.styles[style], q).unwrap();
    LiveMatch::new(seed, c, [team("positional"), team("gegenpress")], NoopSink)
}

#[test]
fn line_is_second_last_opponent_ball_or_halfway() {
    let opp = [
        Vec2::new(5.0, 0.0),
        Vec2::new(30.0, 0.0),
        Vec2::new(20.0, 0.0),
        Vec2::new(10.0, 0.0),
    ];
    // Второй с конца соперник (вратарь = самый дальний).
    assert_eq!(rules::offside_line(&opp, 12.0, 0.0), 20.0);
    // Мяч дальше всех соперников поднимает линию.
    assert_eq!(rules::offside_line(&opp, 40.0, 0.0), 40.0);
    // Середина поля поднимает линию.
    assert_eq!(rules::offside_line(&opp, 12.0, 52.5), 52.5);
    // Один соперник: второй линии нет, остаются мяч и середина.
    assert_eq!(
        rules::offside_line(&[Vec2::new(70.0, 0.0)], 12.0, 52.5),
        52.5
    );
}

#[test]
fn flagged_only_beyond_line_and_margin_and_never_in_own_half() {
    let line = 70.0;
    assert!(!rules::is_offside(70.0, line, 0.0));
    assert!(!rules::is_offside(69.0, line, 0.0));
    assert!(rules::is_offside(71.0, line, 0.0));
    // Допуск в пользу атакующего.
    assert!(!rules::is_offside(70.5, line, 1.0));
    assert!(rules::is_offside(71.5, line, 1.0));
    // Линия не ниже середины поля, поэтому своя половина не может быть офсайдом.
    let line = 52.5;
    assert!(!rules::is_offside(52.5, line, 0.0));
    assert!(!rules::is_offside(40.0, line, 0.0));
}

#[test]
fn flag_probability_is_half_at_line_and_monotonic() {
    let (line, margin, scale) = (70.0, 0.0, 0.5);
    let at_line = rules::flag_probability(line, line, margin, scale);
    assert!((at_line - 0.5).abs() < 1e-6, "на линии {at_line}");
    let xs = [60.0, 68.0, 70.0, 71.0, 73.0];
    for pair in xs.windows(2) {
        let a = rules::flag_probability(pair[0], line, margin, scale);
        let b = rules::flag_probability(pair[1], line, margin, scale);
        assert!(a < b, "p({}) = {a} не меньше p({}) = {b}", pair[0], pair[1]);
    }
}

fn target_mates(target_x: f32) -> [Vec2; 11] {
    let mut p = [Vec2::ZERO; 11];
    for (j, v) in p.iter_mut().enumerate() {
        *v = Vec2::new(50.0 + 0.1 * j as f32, 0.2);
    }
    p[ME] = Vec2::new(50.0, 0.0);
    p[TARGET] = Vec2::new(target_x, 10.0);
    p
}

fn line_opps() -> [Vec2; 11] {
    let mut o = [Vec2::ZERO; 11];
    for (j, v) in o.iter_mut().enumerate() {
        *v = Vec2::new(60.0 + 0.1 * j as f32, -30.0);
    }
    // Вратарь — самый дальний, предпоследний задаёт линию 80.
    o[0] = Vec2::new(95.0, -30.0);
    o[1] = Vec2::new(80.0, -30.0);
    o
}

fn target_utility(target_x: f32) -> f32 {
    let mut c = embedded::config().unwrap();
    c.decision.candidates.stage1_keep = 40;
    c.decision.lookahead.gamma_min = 0.0;
    c.decision.lookahead.gamma_max = 0.0;
    let style = &c.styles["balanced"];
    let team = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let opp = TeamSetup::uniform(&c, "4-3-3", style, c.sandbox.uniform_attr).unwrap();
    let xt = Xt::new(
        c.xt.clone(),
        c.physics.pitch.length_m,
        c.physics.pitch.width_m,
    );
    let (mates, opp_pos, zero) = (target_mates(target_x), line_opps(), [Vec2::ZERO; 11]);
    let ctx = Ctx {
        cfg: &c.decision,
        phys: &c.physics,
        xt: &xt,
        me: ME,
        mates_pos: &mates,
        mates_vel: &zero,
        opp_pos: &opp_pos,
        opp_vel: &zero,
        team: &team,
        opp: &opp,
        held_s: 0.0,
    };
    let cands: Vec<Candidate> = explain(&ctx).into_iter().map(|(c, _)| c).collect();
    cands
        .iter()
        .find(|c| c.slot as usize == TARGET && c.kind == Kind::PassFeet)
        .expect("пас в ноги партнёру не построен")
        .u
}

#[test]
fn pass_to_offside_receiver_has_lower_utility() {
    // Линия 80: получатель в 3 м за линией против 1 м перед ней.
    let beyond = target_utility(83.0);
    let behind = target_utility(79.0);
    assert!(
        beyond < behind,
        "за линией {beyond} не ниже, чем перед линией {behind}"
    );
}

#[test]
fn matches_have_some_offsides_and_restart_is_indirect_free_kick() {
    for seed in 1..=3 {
        let c = embedded::config().unwrap();
        let mut m = fresh(seed, &c);
        let mut offences = 0u32;
        let mut seen_tick = None;
        while !m.is_finished() {
            let end_before = m.clock().half_end_tick;
            m.step();
            let Some(ev) = m.last_offside else { continue };
            if seen_tick == Some(ev.tick) {
                continue;
            }
            seen_tick = Some(ev.tick);
            offences += 1;
            // В тик конца тайма перерыв заменяет любой розыгрыш началом с центра.
            if m.restart_kind() != RestartKind::IndirectFreeKick {
                assert!(
                    m.clock().half_end_tick > end_before,
                    "seed {seed} tick {}: не перерыв и не штрафной",
                    ev.tick
                );
                continue;
            }
            let other = 1 - ev.team as usize;
            let BallState::Dead { team, .. } = m.state else {
                panic!("после офсайда {seed}: состояние {:?}", m.state);
            };
            assert_eq!(team as usize, other, "розыгрыш не сопернику");
            assert_eq!(m.world.ball_pos.x, ev.pos.x);
            assert_eq!(m.world.ball_pos.y, ev.pos.y);
            let mut guard = 0;
            while matches!(m.state, BallState::Dead { .. }) && !m.is_finished() && guard < 2000 {
                m.step();
                guard += 1;
            }
            if !m.is_finished() {
                assert!(
                    matches!(m.state, BallState::Carried { team, .. } if team as usize == other),
                    "после розыгрыша {seed}: {:?}",
                    m.state
                );
            }
        }
        let s = m.stats.offsides;
        assert_eq!(offences, s[0] + s[1], "счётчик {seed}: {s:?}");
        assert!(s[0] + s[1] > 0, "нет офсайдов в seed {seed}");
        assert!(s[0] < 60 && s[1] < 60, "слишком много офсайдов: {s:?}");
    }
}

#[test]
fn disabled_offside_gives_zero_offences() {
    let mut c = embedded::config().unwrap();
    c.rules.offside.enabled = false;
    c.decision.offside.enabled = false;
    let mut m = fresh(1, &c);
    m.run_full();
    assert_eq!(m.stats.offsides, [0, 0]);
}

#[test]
fn same_seed_same_offside_stats() {
    let c = embedded::config().unwrap();
    let mut a = fresh(2, &c);
    let mut b = fresh(2, &c);
    a.run_full();
    b.run_full();
    assert_eq!(a.stats, b.stats);
    assert_eq!(a.stats.offsides, b.stats.offsides);
}
