//! Судья (`REQ-M6-005`): полные матчи — фолы, карточки, преимущество и удаление.

use fsim_core::config::Config;
use fsim_core::context::MatchContext;
use fsim_core::embedded;
use fsim_core::live_match::{BallState, LiveMatch};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rules::{self, RestartKind};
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

fn match_with(c: &Config, seed: u64, ctx: MatchContext) -> LiveMatch<NoopSink> {
    LiveMatch::with_context(seed, c, teams(c), ctx, NoopSink)
}

fn run_minutes(c: &Config, m: &mut LiveMatch<NoopSink>, min: f32) {
    let ticks = (min * 60.0 * c.physics.time.tick_hz as f32) as u32;
    m.run(ticks);
}

#[test]
fn called_foul_is_direct_free_kick_at_spot_for_other_team() {
    let c = cfg();
    let mut m = LiveMatch::new(1, &c, teams(&c), NoopSink);
    let ticks = (90.0 * 60.0 * c.physics.time.tick_hz as f32) as u32;
    let mut seen = 0u32;
    let mut prev_tick = None;
    for _ in 0..ticks {
        m.step();
        let Some(f) = m.last_foul else { continue };
        if !f.called || Some(f.tick) == prev_tick {
            prev_tick = Some(f.tick);
            continue;
        }
        prev_tick = Some(f.tick);
        let BallState::Dead { team, .. } = m.state else {
            panic!("после фола нет остановки: {:?}", m.state);
        };
        assert_ne!(team as usize, f.team as usize, "штрафной не той команде");
        let p = Vec2::new(m.world.ball_pos.x, m.world.ball_pos.y);
        match m.restart_kind() {
            RestartKind::DirectFreeKick => {
                assert!(p.distance(f.spot) < 1.0, "мяч не на точке фола");
            }
            RestartKind::Penalty => {
                assert!(p.y.abs() < 0.1, "мяч не на точке пенальти");
            }
            other => panic!("фол без штрафного: {other:?}"),
        }
        seen += 1;
    }
    assert!(seen > 0, "за матч не зафиксировано ни одного фола");
}

#[test]
fn fouls_cards_and_advantages_stay_bounded_across_seeds() {
    let c = cfg();
    let mut total_reds = 0;
    for seed in 1..=3 {
        let mut m = LiveMatch::new(seed, &c, teams(&c), NoopSink);
        m.run_full();
        let s = m.stats;
        println!(
            "seed {seed}: fouls {:?}, yellows {:?}, reds {:?}, advantages {:?}",
            s.fouls, s.yellows, s.reds, s.advantages
        );
        for k in 0..2 {
            assert!(s.fouls[k] > 0, "seed {seed}: команда {k} без фолов");
            assert!(s.yellows[k] <= 10, "seed {seed}: слишком много жёлтых");
        }
        total_reds += s.reds[0] + s.reds[1];
    }
    assert!(total_reds <= 4, "слишком много удалений: {total_reds}");
}

#[test]
fn advantage_tendency_controls_played_advantages() {
    let c = cfg();
    let mut low = c.context.default;
    low.referee.advantage_tendency = 0.0;
    let mut high = c.context.default;
    high.referee.advantage_tendency = 1.0;
    let (mut zero, mut played) = (0, 0);
    for seed in 1..=3 {
        let mut a = match_with(&c, seed, low);
        let mut b = match_with(&c, seed, high);
        run_minutes(&c, &mut a, 45.0);
        run_minutes(&c, &mut b, 45.0);
        zero += a.stats.advantages[0] + a.stats.advantages[1];
        played += b.stats.advantages[0] + b.stats.advantages[1];
    }
    assert_eq!(zero, 0);
    assert!(played > zero);
}

#[test]
fn home_bias_shifts_called_fouls_against_away_team() {
    let c = cfg();
    let ctx = |bias: f32| MatchContext {
        home: Some(0),
        referee: fsim_core::context::RefereeProfile {
            home_bias: bias,
            ..c.context.default.referee
        },
        ..c.context.default
    };
    let (mut biased, mut neutral) = (0, 0);
    for seed in 1..=3 {
        let mut pro_home = match_with(&c, seed, ctx(1.0));
        let mut pro_away = match_with(&c, seed, ctx(0.0));
        run_minutes(&c, &mut pro_home, 45.0);
        run_minutes(&c, &mut pro_away, 45.0);
        biased += pro_home.stats.fouls[1];
        neutral += pro_away.stats.fouls[1];
    }
    assert!(
        biased > neutral,
        "домашнее смещение не увеличило фолы гостей: {biased} vs {neutral}"
    );
}

#[test]
fn sent_off_player_leaves_pitch_for_good() {
    let c = cfg();
    let mut m = LiveMatch::new(4, &c, teams(&c), NoopSink);
    m.debug_send_off(0, 4);
    assert_eq!(m.stats.reds[0], 1);
    let ticks = (30.0 * 60.0 * c.physics.time.tick_hz as f32) as u32;
    let park = rules::parked_point(0);
    for _ in 0..ticks {
        m.step();
        let p = Vec2::new(m.world.players.pos_x[4], m.world.players.pos_y[4]);
        assert!(p.distance(park) < 0.01, "удалённый вернулся: {p:?}");
        assert_eq!(m.world.players.vel_x[4], 0.0);
        assert_eq!(m.world.players.duty[4], 0);
        let ball = Vec2::new(m.world.ball_pos.x, m.world.ball_pos.y);
        assert!(p.distance(ball) > 50.0);
        if let BallState::Carried { team: 0, slot: 4 } = m.state {
            panic!("удалённый получил мяч");
        }
    }
    // Оставшиеся 9 полевых игроков покрывают поле по ширине.
    let xs: Vec<_> = (1..11)
        .filter(|&i| i != 4)
        .map(|i| m.world.players.pos_x[i])
        .collect();
    let spread =
        xs.iter().cloned().fold(f32::MIN, f32::max) - xs.iter().cloned().fold(f32::MAX, f32::min);
    assert!(
        spread > 10.0,
        "девять игроков не растянуты по полю: {spread}"
    );
    assert_eq!(m.stats.reds[0], 1);
    // Повторное удаление не считается дважды.
    m.debug_send_off(0, 4);
    assert_eq!(m.stats.reds[0], 1);

    // Тот же сид — тот же матч с удалением.
    let mut again = LiveMatch::new(4, &c, teams(&c), NoopSink);
    again.debug_send_off(0, 4);
    again.run(ticks);
    assert_eq!(again.state_hash(), m.state_hash());
    assert_eq!(again.stats.reds, m.stats.reds);
}

#[test]
fn same_seed_same_referee_stats() {
    let c = cfg();
    let mut a = LiveMatch::new(5, &c, teams(&c), NoopSink);
    let mut b = LiveMatch::new(5, &c, teams(&c), NoopSink);
    run_minutes(&c, &mut a, 20.0);
    run_minutes(&c, &mut b, 20.0);
    assert_eq!(a.state_hash(), b.state_hash());
    assert_eq!(a.stats.fouls, b.stats.fouls);
    assert_eq!(a.stats.yellows, b.stats.yellows);
    assert_eq!(a.stats.reds, b.stats.reds);
}
