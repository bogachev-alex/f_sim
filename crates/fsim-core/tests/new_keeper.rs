use fsim_core::config::Config;
use fsim_core::embedded;
use fsim_core::keeper;
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use glam::{Vec2, Vec3};

fn team(c: &Config, style: &str) -> TeamSetup {
    TeamSetup::uniform(c, "4-3-3", &c.styles[style], c.sandbox.uniform_attr).unwrap()
}

fn match_with(c: &Config, seed: u64, a: &str, b: &str) -> LiveMatch<NoopSink> {
    LiveMatch::new(seed, c, [team(c, a), team(c, b)], NoopSink)
}

#[test]
fn keeper_stands_on_ball_posts_bisector() {
    let c = embedded::config().unwrap();
    let mut m = match_with(&c, 1, "positional", "gegenpress");
    let ball = Vec2::new(-30.0, 0.0);
    m.debug_place_ball(ball, Vec2::ZERO);
    m.run(50);
    let half = c.physics.pitch.length_m * 0.5;
    let b = Vec2::new(ball.x + half, ball.y);
    let style = &c.styles["positional"];
    let expected = keeper::position::anchor(
        b,
        c.physics.goal.width_m,
        style.line_height,
        m.team(0).skills[0].gk_positioning,
        &c.keeper.position,
    );
    let p = m.debug_keeper_pos(0);
    let got = Vec2::new(p.x + half, p.y);
    assert!(
        got.distance(expected) < 0.8,
        "keeper {got:?} vs {expected:?}"
    );
}

#[test]
fn higher_command_claims_more_crosses() {
    let base = embedded::config().unwrap();
    let mut counts = [0u32; 2];
    for (idx, attr) in [0.2, 0.9].into_iter().enumerate() {
        let mut c = base.clone();
        c.sandbox.uniform_attr = attr;
        for seed in 1..=100u64 {
            let mut m = match_with(&c, seed, "positional", "wing_play");
            m.run(80);
            let gk = m.debug_keeper_pos(0);
            let ball = gk + Vec2::new(2.0, 1.0);
            m.debug_place_ball_air(ball, Vec3::new(-4.0, 0.0, 2.0));
            m.run(100);
            counts[idx] += m.stats.keeper_claims[0];
        }
    }
    assert!(counts[1] > counts[0], "claims low/high: {counts:?}");
}

#[test]
fn repeated_seed_is_deterministic() {
    let c = embedded::config().unwrap();
    let mut a = match_with(&c, 11, "direct_long_ball", "positional");
    let mut b = match_with(&c, 11, "direct_long_ball", "positional");
    a.run(400);
    b.run(400);
    assert_eq!(a.state_hash(), b.state_hash());
}
