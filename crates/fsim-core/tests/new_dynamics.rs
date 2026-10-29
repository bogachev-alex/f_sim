//! Динамика игрока (`REQ-M6-001`): чистые формулы и один полный матч.

use fsim_core::config::Config;
use fsim_core::dynamics::model;
use fsim_core::dynamics::{DynAttrs, Dynamics};
use fsim_core::embedded;
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::rng::{Rng, Stream};
use fsim_core::sink::NoopSink;

fn cfg() -> Config {
    embedded::config().unwrap()
}

fn attrs(stamina: f32, fitness: f32) -> DynAttrs {
    DynAttrs {
        stamina,
        natural_fitness: fitness,
        recovery: 0.5,
        consistency: 0.5,
        big_matches: 0.5,
        pressure_handling: 0.5,
        leadership: 0.5,
    }
}

fn teams(c: &Config) -> [TeamSetup; 2] {
    let style_a = c.styles.get("positional").unwrap();
    let style_b = c.styles.get("gegenpress").unwrap();
    [
        TeamSetup::uniform(c, "4-3-3", style_a, c.sandbox.uniform_attr).unwrap(),
        TeamSetup::uniform(c, "4-3-3", style_b, c.sandbox.uniform_attr).unwrap(),
    ]
}

fn dynamics(c: &Config, teams: &[TeamSetup; 2], seed: u64) -> Dynamics {
    let mut rng = Rng::new(seed, Stream::Init as u64);
    Dynamics::new(teams, &c.dynamics, &mut rng, 20)
}

#[test]
fn sprint_drains_more_and_stamina_helps() {
    let c = cfg();
    let d = &c.dynamics;
    let a = attrs(0.5, 0.5);
    let walk = model::drain_per_s(2.0, 8.0, &a, 15.0, d);
    let sprint = model::drain_per_s(8.0, 8.0, &a, 15.0, d);
    assert!(
        sprint > walk,
        "спринт {sprint} должен утомлять сильнее {walk}"
    );
    let low = model::drain_per_s(7.0, 8.0, &attrs(0.0, 0.0), 15.0, d);
    let high = model::drain_per_s(7.0, 8.0, &attrs(1.0, 1.0), 15.0, d);
    assert!(high < low, "выносливый {high} должен уставать меньше {low}");
}

#[test]
fn physical_modifier_range() {
    let c = cfg();
    let d = &c.dynamics;
    assert_eq!(model::phys_mult(0.0, d), 1.0);
    let end = model::phys_mult(1.0, d);
    assert!((0.69..=0.71).contains(&end), "к концу матча {end}");
}

#[test]
fn conceding_drops_morale_and_leadership_smooths() {
    let c = cfg();
    let low = teams(&c);
    let mut high = teams(&c);
    for team in high.iter_mut() {
        for a in team.dyn_attrs.iter_mut() {
            a.leadership = 1.0;
        }
    }
    let mut dl = dynamics(&c, &low, 1);
    let mut dh = dynamics(&c, &high, 1);
    let before = dl.morale[0];
    dl.on_conceded(0, &c.dynamics);
    dh.on_conceded(0, &c.dynamics);
    assert!(dl.morale[0] < before, "пропущенный гол снижает мораль");
    assert!(
        dh.morale[0] > dl.morale[0],
        "лидерство сглаживает: {} > {}",
        dh.morale[0],
        dl.morale[0]
    );
}

#[test]
fn low_pressure_handling_swings_more() {
    let c = cfg();
    let teams = teams(&c);
    let mut dl = dynamics(&c, &teams, 1);
    let mut dh = dynamics(&c, &teams, 1);
    for t in 0..2 {
        for a in dh.attrs[t].iter_mut() {
            a.pressure_handling = 1.0;
        }
        for a in dl.attrs[t].iter_mut() {
            a.pressure_handling = 0.0;
        }
    }
    let gain = c.dynamics.confidence.shot_on_target_gain;
    dl.on_shot_on_target(0, 5, &c.dynamics);
    dh.on_shot_on_target(0, 5, &c.dynamics);
    let (lo, hi) = (
        dl.confidence[5] - c.dynamics.confidence.start,
        dh.confidence[5] - c.dynamics.confidence.start,
    );
    assert!(
        lo > hi,
        "низкий pressure_handling даёт больший размах {lo} > {hi}"
    );
    assert!(hi > 0.0 && lo < gain * 2.5);
}

#[test]
fn form_mean_and_spread_by_consistency() {
    let c = cfg();
    let mut rng = Rng::new(7, Stream::Init as u64);
    let mut low = attrs(0.5, 0.5);
    low.consistency = 0.0;
    low.big_matches = 1.0;
    let mut high = low;
    high.consistency = 1.0;
    let stakes = 0.5;
    let (mut sum, mut sq, mut sum2, mut sq2) = (0.0f64, 0.0f64, 0.0f64, 0.0f64);
    let n = 2000;
    for _ in 0..n {
        let a = model::sample_form(&mut rng, &low, stakes, &c.dynamics);
        let b = model::sample_form(&mut rng, &high, stakes, &c.dynamics);
        sum += a as f64;
        sq += (a * a) as f64;
        sum2 += b as f64;
        sq2 += (b * b) as f64;
    }
    let mean = sum / n as f64;
    let mean2 = sum2 / n as f64;
    let shift = model::form_shift(low.big_matches, stakes, &c.dynamics) as f64;
    let target = 1.0 + shift;
    assert!(
        (0.99 * target..=1.01 * target).contains(&mean),
        "среднее {mean}"
    );
    assert!(
        (0.99 * target..=1.01 * target).contains(&mean2),
        "среднее {mean2}"
    );
    let sd = (sq / n as f64 - mean * mean).sqrt();
    let sd2 = (sq2 / n as f64 - mean2 * mean2).sqrt();
    assert!(
        sd2 < sd,
        "высокая consistency даёт меньший разброс {sd2} < {sd}"
    );
}

#[test]
fn full_match_fatigue_and_determinism() {
    let c = cfg();
    let hz = c.physics.time.tick_hz as f32;
    let step = (5.0 * hz) as u32;
    let total = (90.0 * 60.0 * hz) as u32;
    let mut m = LiveMatch::new(1, &c, teams(&c), NoopSink);
    let mut first = Vec::new();
    let mut last = Vec::new();
    let mut tick = 0;
    while tick < total {
        m.run(step);
        tick += step;
        let speed = max_speed(&m);
        if tick <= 15 * 60 * c.physics.time.tick_hz {
            first.push(speed);
        } else if tick > total - 15 * 60 * c.physics.time.tick_hz {
            last.push(speed);
        }
    }
    let mean = |v: &[f32]| v.iter().sum::<f32>() / v.len() as f32;
    let end_fatigue =
        (m.dynamics().mean_outfield_fatigue(0) + m.dynamics().mean_outfield_fatigue(1)) / 2.0;
    assert!(
        (0.25..=0.9).contains(&end_fatigue),
        "усталость к концу {end_fatigue}"
    );
    assert!(
        mean(&last) < mean(&first),
        "скорость в концовке {} ниже стартовой {}",
        mean(&last),
        mean(&first)
    );
    let mut again = LiveMatch::new(1, &c, teams(&c), NoopSink);
    again.run(total);
    assert_eq!(again.state_hash(), m.state_hash());
    assert_eq!(again.dynamics().fatigue, m.dynamics().fatigue);
}

fn max_speed(m: &LiveMatch<NoopSink>) -> f32 {
    let mut best = 0.0f32;
    for n in 0..fsim_core::world::PLAYERS {
        let s = (m.world.players.vel_x[n] * m.world.players.vel_x[n]
            + m.world.players.vel_y[n] * m.world.players.vel_y[n])
            .sqrt();
        best = best.max(s);
    }
    best
}
