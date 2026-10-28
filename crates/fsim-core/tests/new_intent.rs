//! Командное намерение (`REQ-M5-004`): детерминизм, гистерезис, слабый канал и частота смен
//! в матче.

use fsim_core::config::{Config, Style};
use fsim_core::embedded;
use fsim_core::intent::{self, Attack, IntentInput, TeamIntent};
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::value::Xt;
use glam::Vec2;

fn input<'a>(
    cfg: &'a Config,
    xt: &'a Xt,
    style: &'a Style,
    opp: &'a [Vec2],
    ball: Vec2,
    tick: u32,
) -> IntentInput<'a> {
    IntentInput {
        cfg: &cfg.decision.intent,
        xt,
        style,
        ball,
        opp_pos: opp,
        length: cfg.physics.pitch.length_m,
        width: cfg.physics.pitch.width_m,
        score_diff: 0.0,
        minute: 10.0,
        tick,
        hz: cfg.physics.time.tick_hz,
    }
}

#[test]
fn update_is_deterministic_and_holds_min_hold() {
    let cfg = embedded::config().unwrap();
    let xt = Xt::new(
        cfg.xt.clone(),
        cfg.physics.pitch.length_m,
        cfg.physics.pitch.width_m,
    );
    let style = cfg.styles.get("positional").unwrap();
    let width = cfg.physics.pitch.width_m;
    let opp: Vec<Vec2> = (0..5)
        .map(|i| Vec2::new(20.0 + i as f32, -width / 3.0 + i as f32 * 0.5))
        .collect();
    let a = input(&cfg, &xt, style, &opp, Vec2::new(30.0, 0.0), 1000);
    let b = input(&cfg, &xt, style, &opp, Vec2::new(30.0, 0.0), 1000);
    let first = intent::update(&TeamIntent::INITIAL, &a);
    let again = intent::update(&TeamIntent::INITIAL, &b);
    assert_eq!(first.attack, again.attack);
    assert_eq!(first.defence, again.defence);
    assert_eq!(first.since_tick, again.since_tick);

    let min_ticks = (cfg.decision.intent.min_hold_s * cfg.physics.time.tick_hz as f32) as u32;
    let early = input(
        &cfg,
        &xt,
        style,
        &opp,
        Vec2::new(30.0, 0.0),
        first.since_tick + min_ticks - 1,
    );
    let held = intent::update(&first, &early);
    assert!(!held.changed);
    assert_eq!(held.attack, first.attack);
    assert_eq!(held.defence, first.defence);
}

#[test]
fn weak_channel_avoids_dense_left_flank() {
    let cfg = embedded::config().unwrap();
    let xt = Xt::new(
        cfg.xt.clone(),
        cfg.physics.pitch.length_m,
        cfg.physics.pitch.width_m,
    );
    let style = cfg.styles.get("positional").unwrap();
    let (length, width) = (cfg.physics.pitch.length_m, cfg.physics.pitch.width_m);
    let opp: Vec<Vec2> = (0..10)
        .map(|i| Vec2::new(length * 0.85, -width / 3.0 + i as f32 * 0.3))
        .collect();
    let inp = input(&cfg, &xt, style, &opp, Vec2::new(length * 0.7, 0.0), 1000);
    assert_ne!(intent::weak_channel(&inp), intent::LEFT);
    let chosen = intent::update(&TeamIntent::INITIAL, &inp);
    assert_ne!(chosen.attack, Attack::ProgressLeft);
}

fn match_run(seed: u64, ticks: u32, cfg: &Config) -> (u64, [u32; 2]) {
    let style0 = cfg.styles.get("positional").unwrap();
    let style1 = cfg.styles.get("gegenpress").unwrap();
    let teams = [
        TeamSetup::uniform(cfg, "4-3-3", style0, cfg.sandbox.uniform_attr).unwrap(),
        TeamSetup::uniform(cfg, "4-3-3", style1, cfg.sandbox.uniform_attr).unwrap(),
    ];
    let mut m = LiveMatch::new(seed, cfg, teams, NoopSink);
    m.run(ticks);
    (m.state_hash(), m.stats.intent_changes)
}

#[test]
fn twenty_minute_match_changes_intent_and_is_stable() {
    let cfg = embedded::config().unwrap();
    let hz = cfg.physics.time.tick_hz;
    let ticks = 20 * 60 * hz;
    let (hash_a, changes_a) = match_run(7, ticks, &cfg);
    let (hash_b, _) = match_run(7, ticks, &cfg);
    println!("intent_changes = {changes_a:?}, hash = {hash_a:#018x}");
    assert_eq!(hash_a, hash_b);
    let seconds = ticks as f32 / hz as f32;
    for ch in changes_a {
        assert!(
            ch as f32 >= seconds / 3.0,
            "намерение меняется реже раза в 3 с: {ch} смен за {seconds} с"
        );
        assert!(
            ch as f32 <= seconds / 0.5,
            "намерение дёргается чаще раза в 0.5 с: {ch} смен за {seconds} с"
        );
    }
}
