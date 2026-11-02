//! Пробелы покрытия правил M6 (`REQ-M6-002`..`REQ-M6-009`): структура матча, офсайд после
//! остановок, возврат преимущества, строгость судьи, контекст и динамика.

use fsim_core::clock::Phase;
use fsim_core::config::Config;
use fsim_core::context::{MatchContext, RefereeProfile};
use fsim_core::dynamics::{model, Dynamics};
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::physics::body::BodyParams;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rng::{Rng, Stream};
use fsim_core::rules::RestartKind;
use fsim_core::sink::NoopSink;
use fsim_core::world::PLAYERS;
use glam::Vec2;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn teams(c: &Config) -> [TeamSetup; 2] {
    [
        TeamSetup::uniform(c, "4-3-3", &c.styles["positional"], c.sandbox.uniform_attr).unwrap(),
        TeamSetup::uniform(c, "4-3-3", &c.styles["gegenpress"], c.sandbox.uniform_attr).unwrap(),
    ]
}

fn ticks(c: &Config, secs: f32) -> u32 {
    (secs * c.physics.time.tick_hz as f32) as u32
}

#[test]
fn kickoff_places_ball_at_centre_for_first_team() {
    let c = cfg();
    let mut m = LiveMatch::new(1, &c, teams(&c), NoopSink);
    assert!(m.world.ball_pos.x.abs() < 1e-4 && m.world.ball_pos.y.abs() < 1e-4);
    assert!(matches!(m.state, BallState::Dead { team: 0, .. }));
    m.run(ticks(&c, 2.0));
    assert!(m.stats.possessions[0] > 0, "первый розыгрыш не у команды 0");
}

#[test]
fn second_half_keeps_attack_direction() {
    let c = cfg();
    let mut m = LiveMatch::new(1, &c, teams(&c), NoopSink);
    let limit = ticks(&c, 50.0 * 60.0);
    for _ in 0..limit {
        m.step();
        if m.phase() == Phase::SecondHalf {
            break;
        }
    }
    assert_eq!(m.phase(), Phase::SecondHalf);
    assert!(m.world.players.pos_x[0] < 0.0, "вратарь 0 не у своих ворот");
    assert!(
        m.world.players.pos_x[11] > 0.0,
        "вратарь 1 не у своих ворот"
    );
}

fn restart_to_carried(c: &Config, kind: RestartKind, point: Vec2) -> LiveMatch<NoopSink> {
    let mut m = LiveMatch::new(1, c, teams(c), NoopSink);
    m.debug_start_dead(0, point, kind);
    let taker = match m.state {
        BallState::Dead { taker, .. } => taker as usize,
        s => panic!("нет остановки: {s:?}"),
    };
    m.world.players.pos_x[taker] = point.x;
    m.world.players.pos_y[taker] = point.y;
    m.world.players.vel_x[taker] = 0.0;
    m.world.players.vel_y[taker] = 0.0;
    for _ in 0..ticks(c, 4.0) {
        m.step();
        if matches!(m.state, BallState::Carried { team: 0, .. }) {
            return m;
        }
    }
    panic!("{kind:?}: исполнитель не получил мяч");
}

#[test]
fn restart_first_pass_is_onside() {
    let c = cfg();
    let (hl, hw) = (
        c.physics.pitch.length_m * 0.5,
        c.physics.pitch.width_m * 0.5,
    );
    for (kind, point) in [
        (RestartKind::ThrowIn, Vec2::new(10.0, hw - 0.4)),
        (RestartKind::GoalKick, Vec2::new(-hl + 5.0, 0.0)),
        (RestartKind::Corner, Vec2::new(hl - 0.2, hw - 0.2)),
    ] {
        let m = restart_to_carried(&c, kind, point);
        assert!(
            m.debug_offside_exempt(),
            "{kind:?}: первый пас после остановки должен быть вне офсайда"
        );
        assert_eq!(m.stats.offsides, [0, 0]);
    }
}

#[test]
fn advantage_is_called_back_when_play_is_lost() {
    let c = cfg();
    let ctx = MatchContext {
        referee: RefereeProfile {
            advantage_tendency: 1.0,
            ..c.context.default.referee
        },
        ..c.context.default
    };
    let mut m = LiveMatch::with_context(1, &c, teams(&c), ctx, NoopSink);
    let mut prev: Option<(u32, Vec2, u8)> = None;
    let mut called_back = 0u32;
    for _ in 0..ticks(&c, 45.0 * 60.0) {
        m.step();
        let Some(f) = m.last_foul else { continue };
        if let Some((tick, spot, team)) = prev {
            if f.called && f.team == team && f.spot == spot && f.tick > tick {
                called_back += 1;
            }
        }
        prev = Some((f.tick, f.spot, f.team));
    }
    assert!(
        m.stats.advantages.iter().sum::<u32>() > 0,
        "преимуществ не было"
    );
    assert!(called_back > 0, "ни одного возврата преимущества");
}

#[test]
fn strictness_raises_called_fouls_and_cards() {
    let c = cfg();
    let ctx = |strictness: f32| MatchContext {
        referee: RefereeProfile {
            strictness,
            ..c.context.default.referee
        },
        ..c.context.default
    };
    let (mut lo, mut hi) = ([0u32; 3], [0u32; 3]);
    for seed in 1..=3u64 {
        let mut a = LiveMatch::with_context(seed, &c, teams(&c), ctx(0.0), NoopSink);
        let mut b = LiveMatch::with_context(seed, &c, teams(&c), ctx(1.0), NoopSink);
        a.run(ticks(&c, 45.0 * 60.0));
        b.run(ticks(&c, 45.0 * 60.0));
        for (acc, s) in [(&mut lo, &a.stats), (&mut hi, &b.stats)] {
            acc[0] += s.fouls[0] + s.fouls[1];
            acc[1] += s.yellows[0] + s.yellows[1];
            acc[2] += s.reds[0] + s.reds[1];
        }
    }
    assert!(hi[0] > lo[0], "фолы: строгий {hi:?} vs мягкий {lo:?}");
    assert!(hi[1] > lo[1], "жёлтые: строгий {hi:?} vs мягкий {lo:?}");
    assert!(hi[2] > lo[2], "красные: строгий {hi:?} vs мягкий {lo:?}");
}

#[test]
fn fatigue_lowers_effective_skills_and_pause_recovers() {
    let c = cfg();
    let all = teams(&c);
    let mut rng = Rng::new(1, Stream::Init as u64);
    let mut d = Dynamics::new(&all, &c.dynamics, &mut rng, c.physics.time.tick_hz);
    let mut setup = all[0].clone();
    let b0 = BodyParams {
        max_speed: 0.0,
        accel: 0.0,
        decel: 0.0,
        lat_accel: 0.0,
    };
    let mut body = [b0; PLAYERS];
    let (control0, speed0) = (setup.skills[5].control, setup.body[5].max_speed);
    d.fatigue[5] = 1.0;
    d.refresh_player(0, 5, &mut setup, &mut body, &c.dynamics);
    let tired_control = setup.skills[5].control;
    assert!(tired_control < control0, "усталость не снизила технику");
    assert!(
        setup.body[5].max_speed < speed0,
        "усталость не снизила скорость"
    );
    let tired = d.fatigue[5];
    d.recover(1000.0, &c.dynamics);
    assert!(d.fatigue[5] < tired, "пауза не восстановила усталость");
    d.refresh_player(0, 5, &mut setup, &mut body, &c.dynamics);
    assert!(
        setup.skills[5].control > tired_control,
        "навык не восстановился"
    );
}

#[test]
fn confidence_rises_and_falls_and_card_hurts_morale() {
    let c = cfg();
    let all = teams(&c);
    let mut rng = Rng::new(1, Stream::Init as u64);
    let mut d = Dynamics::new(&all, &c.dynamics, &mut rng, c.physics.time.tick_hz);
    let before = d.confidence[5];
    d.on_tackle_won(0, 5, &c.dynamics);
    assert!(d.confidence[5] > before, "уверенность не выросла");
    let peak = d.confidence[5];
    d.on_pass_lost(0, 5, &c.dynamics);
    assert!(d.confidence[5] < peak, "уверенность не упала");
    let (morale, confidence) = (d.morale[0], d.confidence[5]);
    let card = &c.referee.card;
    d.on_card(0, 5, card.morale_loss, card.confidence_loss, &c.dynamics);
    assert!(d.morale[0] < morale, "карточка не снизила мораль");
    assert!(
        d.confidence[5] < confidence,
        "карточка не снизила уверенность"
    );
}

#[test]
fn pitch_quality_and_stakes_move_intended_quantities() {
    let c = cfg();
    let bad = MatchContext {
        pitch_quality: 0.1,
        ..MatchContext::default()
    };
    let good = MatchContext {
        pitch_quality: 0.9,
        ..MatchContext::default()
    };
    assert!(
        bad.reception_penalty(&c.context) > good.reception_penalty(&c.context),
        "плохое поле не повышает штраф приёма"
    );
    assert!(
        model::form_shift(1.0, 1.0, &c.dynamics) > model::form_shift(1.0, 0.0, &c.dynamics),
        "ставки не сдвигают форму"
    );
    let all = teams(&c);
    let mut rng = Rng::new(1, Stream::Init as u64);
    let low = {
        let ctx = MatchContext {
            stakes: 0.0,
            ..MatchContext::default()
        };
        let mut d = Dynamics::with_context(&all, &c.dynamics, &ctx, &c.context, &mut rng, 20);
        let base = d.confidence[5];
        d.on_shot_on_target(0, 5, &c.dynamics);
        d.confidence[5] - base
    };
    let high = {
        let ctx = MatchContext {
            stakes: 1.0,
            ..MatchContext::default()
        };
        let mut d = Dynamics::with_context(&all, &c.dynamics, &ctx, &c.context, &mut rng, 20);
        let base = d.confidence[5];
        d.on_shot_on_target(0, 5, &c.dynamics);
        d.confidence[5] - base
    };
    assert!(high > low, "ставки не усиливают размах уверенности");
}
