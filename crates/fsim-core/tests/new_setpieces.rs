//! Стандарты (`REQ-M6-006`): расстановки аута и удара от ворот, ограничения первого паса.

use fsim_core::config::Config;
use fsim_core::decision::Kind;
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::positioning::world_to_team;
use fsim_core::rules::RestartKind;
use fsim_core::setpieces::{self, PitchDims, PENALTY_AREA_DEPTH_M, PENALTY_AREA_WIDTH_M, SLOTS};
use fsim_core::sink::NoopSink;
use glam::Vec2;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn team(c: &Config, style: &str) -> TeamSetup {
    TeamSetup::uniform(c, "4-3-3", &c.styles[style], c.sandbox.uniform_attr).unwrap()
}

fn anchors(t: &TeamSetup) -> [Vec2; SLOTS] {
    core::array::from_fn(|i| Vec2::new(t.slots[i].x, t.slots[i].y))
}

fn pitch(c: &Config) -> PitchDims {
    PitchDims {
        length_m: c.physics.pitch.length_m,
        width_m: c.physics.pitch.width_m,
    }
}

fn match_stats(c: &Config, seed: u64, a: &str, b: &str) -> LiveMatch<NoopSink> {
    LiveMatch::new(seed, c, [team(c, a), team(c, b)], NoopSink)
}

#[test]
fn throw_in_layout_puts_outlets_inside_and_clears_thrower() {
    let c = cfg();
    let p = pitch(&c);
    let own = team(&c, "positional");
    let opp = team(&c, "gegenpress");
    let point = Vec2::new(30.0, p.width_m * 0.5 - 0.2);
    let l = setpieces::layout(
        RestartKind::ThrowIn,
        &setpieces::LayoutInput {
            taker: 7,
            point,
            own: &anchors(&own),
            opp: &anchors(&opp),
            own_team: &own,
            opp_team: &opp,
            pitch: p,
            cfg: &c.setpieces,
        },
    );
    assert_eq!(l.own[7], point);
    for slot in l.outlets {
        assert_ne!(slot, usize::MAX, "три варианта аута обязательны");
        let q = l.own[slot];
        assert!(q.x > 0.0 && q.x < p.length_m, "аут за линией ворот");
        assert!(
            q.y.abs() < p.width_m * 0.5,
            "вариант аута за боковой линией"
        );
    }
    for q in l.opp {
        assert!(
            q.distance(point) >= setpieces::THROW_IN_MARK_DISTANCE_M - 1e-3,
            "соперник ближе 2 м к точке аута"
        );
    }
    assert_eq!(l.markers, c.setpieces.throw_in.markers as usize);
}

#[test]
fn goal_kick_layout_keeps_opponents_out_and_spreads_centre_backs() {
    let c = cfg();
    let p = pitch(&c);
    let own = team(&c, "positional");
    let opp = team(&c, "gegenpress");
    let point = Vec2::new(setpieces::GOAL_AREA_DEPTH_M, 0.0);
    let l = setpieces::layout(
        RestartKind::GoalKick,
        &setpieces::LayoutInput {
            taker: 0,
            point,
            own: &anchors(&own),
            opp: &anchors(&opp),
            own_team: &own,
            opp_team: &opp,
            pitch: p,
            cfg: &c.setpieces,
        },
    );
    for (i, q) in l.opp.iter().enumerate().skip(1) {
        assert!(
            q.x >= PENALTY_AREA_DEPTH_M || q.y.abs() >= PENALTY_AREA_WIDTH_M * 0.5,
            "соперник {i} в штрафной: {q:?}"
        );
    }
    let cbs: Vec<usize> = (0..SLOTS)
        .filter(|&i| matches!(own.slots[i].pos, fsim_core::data::Position::CB))
        .collect();
    assert_eq!(cbs.len(), 2, "в 4-3-3 два центральных защитника");
    let spread = (l.own[cbs[0]].y - l.own[cbs[1]].y).abs();
    assert!(
        spread >= c.setpieces.goal_kick.cb_spread_m - 1e-3,
        "центральные защитники не разведены"
    );
}

#[test]
fn restart_decision_is_limited_over_200_seeds() {
    let c = cfg();
    let hz = c.physics.time.tick_hz;
    let half_len = c.physics.pitch.length_m * 0.5;
    let throw_mask =
        (1 << Kind::PassFeet as u8) | (1 << Kind::PassSpace as u8) | (1 << Kind::Long as u8);
    let goal_mask = throw_mask | (1 << Kind::Clearance as u8);
    let mut checked = 0;
    for seed in 0..200u64 {
        let mut m = match_stats(&c, seed, "positional", "gegenpress");
        let mut pending: Option<(u8, RestartKind, u32, u8)> = None;
        for _ in 0..hz * 5 * 60 {
            if pending.is_none() {
                if let Some((t, kind)) = m.restart_restriction() {
                    if let BallState::Dead { taker, .. } = m.state {
                        pending = Some((t, kind, m.world.tick, taker));
                    }
                }
            }
            m.step();
            let Some((t, kind, dead_tick, taker)) = pending else {
                continue;
            };
            if m.restart_restriction().is_some() {
                continue;
            }
            if m.decision_team != t || m.decision_tick < dead_tick {
                pending = None;
                continue;
            }
            let Some(ref d) = m.last_decision else {
                continue;
            };
            let allowed = match kind {
                RestartKind::ThrowIn => throw_mask,
                RestartKind::GoalKick => goal_mask,
                _ => u16::MAX,
            };
            assert!(
                allowed & (1 << d.chosen.kind as u8) != 0,
                "seed {seed}: запрещённый вид {:?} после {:?}",
                d.chosen.kind,
                kind
            );
            if kind == RestartKind::ThrowIn {
                let local = taker as usize % SLOTS;
                let skill = m.team(t as usize).skills[local].long_pass;
                let tcfg = &c.setpieces.throw_in;
                let limit = tcfg.base_m + tcfg.long_throw_gain_m * skill;
                let from = world_to_team(
                    t as usize,
                    Vec2::new(
                        m.world.players.pos_x[taker as usize],
                        m.world.players.pos_y[taker as usize],
                    ),
                    half_len,
                );
                assert!(
                    d.chosen.point.distance(from) <= limit + 0.05,
                    "seed {seed}: пас с аута дальше предела"
                );
            }
            checked += 1;
            break;
        }
    }
    assert!(
        checked >= 50,
        "слишком мало проверенных стандартов: {checked}"
    );
}

#[test]
fn full_matches_have_football_restart_counts_and_determinism() {
    let c = cfg();
    let mut throw_ins = 0;
    let mut throw_ok = 0;
    let mut goal_kicks = 0;
    for seed in 1..=3u64 {
        let mut m = match_stats(&c, seed, "positional", "gegenpress");
        m.run_full();
        throw_ins += m.stats.restarts[2].iter().sum::<u32>();
        throw_ok += m.stats.restart_first_pass_ok[2].iter().sum::<u32>();
        goal_kicks += m.stats.restarts[1].iter().sum::<u32>();
    }
    assert!(throw_ins > 20, "мало аута: {throw_ins}");
    assert!(goal_kicks > 5, "мало ударов от ворот: {goal_kicks}");
    assert!(
        throw_ok * 2 >= throw_ins,
        "первый пас с аута завершён лишь {throw_ok}/{throw_ins}"
    );
    let a = match_stats(&c, 1, "positional", "gegenpress");
    let mut a = a;
    a.run_full();
    let mut b = match_stats(&c, 1, "positional", "gegenpress");
    b.run_full();
    assert_eq!(a.stats, b.stats, "статистика зависит от повторного запуска");
}

#[test]
fn goal_kick_style_changes_short_share() {
    let c = cfg();
    let mut positional_short = 0u32;
    let mut positional_long = 0u32;
    let mut direct_short = 0u32;
    let mut direct_long = 0u32;
    for seed in 1..=3u64 {
        let mut p = match_stats(&c, seed, "positional", "balanced");
        p.run_full();
        positional_short += p.stats.goal_kicks_short[0];
        positional_long += p.stats.goal_kicks_long[0];
        let mut d = match_stats(&c, seed, "direct_long_ball", "balanced");
        d.run_full();
        direct_short += d.stats.goal_kicks_short[0];
        direct_long += d.stats.goal_kicks_long[0];
    }
    let ps = positional_short as f32 / (positional_short + positional_long).max(1) as f32;
    let ds = direct_short as f32 / (direct_short + direct_long).max(1) as f32;
    assert!(
        ps > ds,
        "доля коротких ударов от ворот: positional {ps:.2}, direct {ds:.2}"
    );
}
