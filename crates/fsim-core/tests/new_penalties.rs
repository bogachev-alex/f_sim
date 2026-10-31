//! Пенальти (`REQ-M6-006`): площадь, расстановка, дуэль бьющего и вратаря, правило штрафной.

use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rules::RestartKind;
use fsim_core::setpieces::{
    self, PitchDims, PENALTY_AREA_DEPTH_M, PENALTY_AREA_WIDTH_M, PENALTY_MARK_M, SLOTS,
    WALL_DISTANCE_M,
};
use fsim_core::sink::NoopSink;
use glam::Vec2;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn teams(c: &Config) -> [TeamSetup; 2] {
    let q = c.sandbox.uniform_attr;
    [
        TeamSetup::uniform(c, "4-3-3", &c.styles["positional"], q).unwrap(),
        TeamSetup::uniform(c, "4-3-3", &c.styles["gegenpress"], q).unwrap(),
    ]
}

fn pitch(c: &Config) -> PitchDims {
    PitchDims {
        length_m: c.physics.pitch.length_m,
        width_m: c.physics.pitch.width_m,
    }
}

fn set_skills(t: &mut TeamSetup, penalty: f32, gk: f32) {
    for i in 1..SLOTS {
        t.skills[i].penalty = penalty;
    }
    t.skills[0].gk_shot_stop = gk;
}

fn penalty_mark(p: PitchDims, attacking: usize) -> Vec2 {
    let half = p.length_m * 0.5;
    let goal_x = if attacking == 0 { half } else { -half };
    Vec2::new(goal_x - goal_x.signum() * PENALTY_MARK_M, 0.0)
}

#[test]
fn penalty_area_geometry_both_ends() {
    let c = cfg();
    let p = pitch(&c);
    let (half, d, w) = (
        p.length_m * 0.5,
        PENALTY_AREA_DEPTH_M,
        PENALTY_AREA_WIDTH_M * 0.5,
    );
    // Свои ворота команды 0 на −X, команды 1 на +X.
    let cases = [
        (Vec2::new(-half + 5.0, 0.0), 0, true),
        (Vec2::new(-half + d, w), 0, true),
        (Vec2::new(-half + d + 0.01, 0.0), 0, false),
        (Vec2::new(-half + 5.0, w + 0.01), 0, false),
        (Vec2::new(-half - 0.5, 0.0), 0, false),
        (Vec2::new(half - d, -w), 1, true),
        (Vec2::new(half - d - 0.01, 0.0), 1, false),
        (Vec2::new(0.0, 0.0), 1, false),
    ];
    for (point, team, inside) in cases {
        assert_eq!(
            setpieces::in_penalty_area(point, team, p),
            inside,
            "{point:?} team {team}"
        );
    }
    let pen = &c.setpieces.penalty;
    let (low, high) = (
        setpieces::keeper_correct_p(0.1, 0.9, pen),
        setpieces::keeper_correct_p(0.9, 0.1, pen),
    );
    assert_eq!(low, pen.keeper_p_min);
    assert_eq!(high, pen.keeper_p_max);
    assert!(low < high);
}

#[test]
fn layout_taker_best_penalty_and_others_clear() {
    let c = cfg();
    let p = pitch(&c);
    let mut t = teams(&c);
    set_skills(&mut t[0], 0.2, 0.5);
    t[0].skills[8].penalty = 0.95;
    t[0].skills[9].penalty = 0.9;
    let taker = setpieces::choose_penalty_taker(&t[0], &[false; 22], 0, None);
    assert_eq!(taker, 8);

    let own = core::array::from_fn(|i| Vec2::new(t[0].slots[i].x, t[0].slots[i].y));
    let opp = core::array::from_fn(|i| Vec2::new(t[1].slots[i].x, t[1].slots[i].y));
    let input = setpieces::LayoutInput {
        taker,
        point: penalty_mark(p, 0),
        own: &own,
        opp: &opp,
        own_team: &t[0],
        opp_team: &t[1],
        pitch: p,
        cfg: &c.setpieces,
    };
    let l = setpieces::layout(RestartKind::Penalty, &input);
    let mark = Vec2::new(p.length_m - PENALTY_MARK_M, 0.0);
    assert!(l.own[taker].distance(mark) < 0.01, "бьющий не на точке");
    assert!(l.opp[0].y.abs() < 0.01, "вратарь не по центру");
    assert!(l.opp[0].x > p.length_m - 1.0, "вратарь не на линии");
    for n in (0..SLOTS)
        .filter(|&i| i != taker)
        .map(|i| l.own[i])
        .chain(l.opp.iter().skip(1).copied())
    {
        assert!(n.distance(mark) >= WALL_DISTANCE_M, "ближе 9,15 м: {n:?}");
        assert!(!setpieces::in_penalty_area(n, 1, p), "в площади: {n:?}");
    }
}

fn run_penalty(seed: u64, taker: f32, gk: f32) -> (bool, bool, bool) {
    let c = cfg();
    let mut ts = teams(&c);
    set_skills(&mut ts[0], taker, 0.5);
    set_skills(&mut ts[1], taker, gk);
    let mut m = LiveMatch::new(seed, &c, ts, NoopSink);
    m.debug_award_penalty(0, None);
    for _ in 0..2000 {
        m.step();
        let s = m.stats;
        if s.penalty_goals[0] + s.penalty_saved[1] + s.penalty_missed[0] > 0 {
            return (
                s.penalty_goals[0] > 0,
                s.penalty_saved[1] > 0,
                s.penalty_missed[0] > 0,
            );
        }
    }
    panic!("пенальти seed {seed} не разыгран за 2000 тиков");
}

#[test]
fn forced_penalties_convert_and_skill_matters() {
    let mut rate = (0, 0, 0);
    for seed in 1..=120u64 {
        let (g, s, m) = run_penalty(seed, 0.6, 0.5);
        rate.0 += g as u32;
        rate.1 += s as u32;
        rate.2 += m as u32;
    }
    let p = rate.0 as f32 / 120.0;
    println!("penalties: {rate:?}, rate {p:.3}");
    assert!((0.60..=0.92).contains(&p), "конверсия {p:.3}");

    let (mut hg, mut hs, mut lg, mut ls) = (0, 0, 0, 0);
    let (mut gg, mut gs, mut wg, mut ws) = (0, 0, 0, 0);
    for seed in 1..=100 {
        let (g, s, _) = run_penalty(seed, 0.95, 0.5);
        hg += g as u32;
        hs += s as u32;
        let (g, s, _) = run_penalty(seed, 0.2, 0.5);
        lg += g as u32;
        ls += s as u32;
        let (g, s, _) = run_penalty(seed, 0.6, 0.9);
        gg += g as u32;
        gs += s as u32;
        let (g, s, _) = run_penalty(seed, 0.6, 0.1);
        wg += g as u32;
        ws += s as u32;
    }
    assert!(hg > lg + 5, "навык бьющего: {hg} против {lg}");
    assert!(ls > hs + 5, "слабый бьющий: {hs} против {ls}");
    assert!(wg > gg + 5, "сильный вратарь: {wg} против {gg}");
    assert!(gs > ws + 5, "сейвы вратаря: {gs} против {ws}");
}

#[test]
fn penalty_goal_scores_once_and_kickoff_to_other_team() {
    let c = cfg();
    let mut found = false;
    for seed in 1..=120u64 {
        if !run_penalty(seed, 0.8, 0.3).0 {
            continue;
        }
        found = true;
        let mut ts = teams(&c);
        set_skills(&mut ts[0], 0.8, 0.5);
        let mut m = LiveMatch::new(seed, &c, ts, NoopSink);
        m.debug_award_penalty(0, None);
        for _ in 0..2000 {
            m.step();
            if m.stats.penalty_goals[0] > 0 {
                break;
            }
        }
        assert_eq!(m.stats.goals[0], 1, "гол с пенальти не учтён один раз");
        assert_eq!(m.restart_kind(), RestartKind::Kickoff);
        let BallState::Dead { team, .. } = m.state else {
            panic!("после гола нет начала с центра: {:?}", m.state);
        };
        assert_eq!(team, 1, "начало с центра не другой команде");
        break;
    }
    assert!(found, "ни одного гола с пенальти за 120 попыток");
}

#[test]
fn foul_in_box_is_penalty_otherwise_free_kick() {
    let c = cfg();
    let p = pitch(&c);
    let hz = c.physics.time.tick_hz as f32;
    let mut total_penalties = 0u32;
    for seed in 1..=4u64 {
        let mut m = LiveMatch::new(seed, &c, teams(&c), NoopSink);
        let mut prev = None;
        for _ in 0..(90.0 * 60.0 * hz) as u32 {
            m.step();
            let Some(f) = m.last_foul else { continue };
            if !f.called || Some(f.tick) == prev {
                prev = Some(f.tick);
                continue;
            }
            prev = Some(f.tick);
            let defending = f.team as usize;
            let kind = m.restart_kind();
            if setpieces::in_penalty_area(f.spot, defending, p) {
                total_penalties += 1;
                assert_eq!(kind, RestartKind::Penalty, "seed {seed}: фол в штрафной");
                let ball = Vec2::new(m.world.ball_pos.x, m.world.ball_pos.y);
                let mark = penalty_mark(p, 1 - defending);
                assert!(ball.distance(mark) < 0.5, "seed {seed}: мяч не на точке");
            } else {
                assert_eq!(
                    kind,
                    RestartKind::DirectFreeKick,
                    "seed {seed}: фол вне штрафной"
                );
            }
        }
    }
    assert!(total_penalties > 0, "ни одного пенальти за 4 матча");
}
