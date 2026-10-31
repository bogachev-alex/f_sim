//! Контекст матча (`REQ-M6-003`): нейтральность по умолчанию, дождь, температура, трибуны,
//! ветер и статистика точности паса при плохих условиях.

use fsim_core::config::Config;
use fsim_core::context::MatchContext;
use fsim_core::embedded;
use fsim_core::live_match::LiveMatch;
use fsim_core::physics::ball::{BallEnv, BallModel};
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use glam::Vec3;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn teams(c: &Config) -> [TeamSetup; 2] {
    [
        TeamSetup::uniform(c, "4-3-3", &c.styles["positional"], c.sandbox.uniform_attr).unwrap(),
        TeamSetup::uniform(c, "4-3-3", &c.styles["gegenpress"], c.sandbox.uniform_attr).unwrap(),
    ]
}

fn match_with(c: &Config, seed: u64, ctx: MatchContext) -> LiveMatch<NoopSink> {
    LiveMatch::with_context(seed, c, teams(c), ctx, NoopSink)
}

fn minutes(c: &Config, m: &mut LiveMatch<NoopSink>, min: f32) {
    let ticks = (min * 60.0 * c.physics.time.tick_hz as f32) as u32;
    m.run(ticks);
}

#[test]
fn neutral_default_matches_new() {
    let c = cfg();
    let mut a = LiveMatch::new(7, &c, teams(&c), NoopSink);
    let mut b = match_with(&c, 7, c.context.default);
    assert_eq!(a.context(), &c.context.default);
    minutes(&c, &mut a, 2.0);
    minutes(&c, &mut b, 2.0);
    assert_eq!(a.state_hash(), b.state_hash());
}

#[test]
fn rain_lowers_control_long_pass_and_cross_only() {
    let c = cfg();
    let dry = match_with(&c, 3, MatchContext::default());
    let wet_ctx = MatchContext {
        rain: 1.0,
        ..MatchContext::default()
    };
    let wet = match_with(&c, 3, wet_ctx);
    for slot in 0..11 {
        let (d, w) = (&dry.team(0).skills[slot], &wet.team(0).skills[slot]);
        assert!(w.control < d.control, "control слот {slot}");
        assert!(w.long_pass < d.long_pass, "long_pass слот {slot}");
        assert!(w.cross < d.cross, "cross слот {slot}");
        assert_eq!(w.short_pass, d.short_pass, "short_pass слот {slot}");
        assert_eq!(w.dribble, d.dribble, "dribble слот {slot}");
        assert_eq!(w.tackle, d.tackle, "tackle слот {slot}");
    }
}

#[test]
fn heat_adds_fatigue() {
    let c = cfg();
    let cool_ctx = MatchContext {
        temperature_c: 15.0,
        ..MatchContext::default()
    };
    let hot_ctx = MatchContext {
        temperature_c: 35.0,
        ..MatchContext::default()
    };
    let mut cool = match_with(&c, 5, cool_ctx);
    let mut hot = match_with(&c, 5, hot_ctx);
    minutes(&c, &mut cool, 20.0);
    minutes(&c, &mut hot, 20.0);
    let (fc, fh) = (
        cool.dynamics().mean_outfield_fatigue(0),
        hot.dynamics().mean_outfield_fatigue(0),
    );
    assert!(fh > fc, "усталость в жару {fh} > {fc}");
}

#[test]
fn home_crowd_shifts_morale_and_confidence() {
    let c = cfg();
    let full = MatchContext {
        home: Some(0),
        crowd_fill: 1.0,
        ..MatchContext::default()
    };
    let m = match_with(&c, 2, full);
    assert!(m.dynamics().morale[0] > m.dynamics().morale[1]);
    assert!(
        m.dynamics().mean_confidence(0) > m.dynamics().mean_confidence(1),
        "уверенность хозяев выше"
    );

    let empty = MatchContext {
        home: Some(0),
        crowd_fill: 0.0,
        ..MatchContext::default()
    };
    let m = match_with(&c, 2, empty);
    assert_eq!(m.dynamics().morale[0], m.dynamics().morale[1]);
    assert_eq!(
        m.dynamics().mean_confidence(0),
        m.dynamics().mean_confidence(1)
    );
}

#[test]
fn wind_carries_the_ball_downwind() {
    let c = cfg();
    let model = BallModel::new(&c.physics);
    let dt = c.physics.dt();
    let r = model.radius();
    let launch = |env: &BallEnv| {
        let mut pos = Vec3::new(0.0, 0.0, r);
        let mut vel = Vec3::new(8.0, 0.0, 7.0);
        for _ in 0..(4.0 / dt) as u32 {
            model.step(&mut pos, &mut vel, env, dt);
        }
        pos.x
    };
    let calm = BallEnv::default();
    let windy = BallEnv {
        wind: glam::Vec2::new(8.0, 0.0),
        ..BallEnv::default()
    };
    let (x0, x1) = (launch(&calm), launch(&windy));
    assert!(x1 > x0, "по ветру мяч улетает дальше: {x1} > {x0}");
}

#[test]
fn bad_weather_lowers_pass_accuracy() {
    let c = cfg();
    let bad_ctx = MatchContext {
        rain: 1.0,
        pitch_quality: 0.2,
        ..MatchContext::default()
    };
    let (mut good, mut total) = ((0u32, 0u32), (0u32, 0u32));
    for seed in 1..=6 {
        let mut a = match_with(&c, seed, MatchContext::default());
        let mut b = match_with(&c, seed, bad_ctx);
        minutes(&c, &mut a, 15.0);
        minutes(&c, &mut b, 15.0);
        for k in 0..2 {
            good.0 += a.stats.passes_ok[k];
            good.1 += a.stats.passes[k];
            total.0 += b.stats.passes_ok[k];
            total.1 += b.stats.passes[k];
        }
    }
    assert!(good.1 > 0 && total.1 > 0, "матчи без передач");
    let (g, t) = (
        good.0 as f32 / good.1 as f32,
        total.0 as f32 / total.1 as f32,
    );
    assert!(t < g, "точность в плохую погоду {t} < {g}");
}
