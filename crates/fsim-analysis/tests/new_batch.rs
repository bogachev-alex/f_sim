//! Пакетный прогон, агрегаты и цели (`REQ-M7-003`).

use fsim_analysis::aggregate::{self, ci95, mean, sample_sd, wilson, Estimate};
use fsim_analysis::record::MatchRecord;
use fsim_analysis::runner::{run_batch, BatchSpec, HomeMode};
use fsim_analysis::targets::{status, Status, Targets};
use fsim_core::config::Config;
use fsim_core::telemetry::Telemetry;
use fsim_gen::GenConfig;
use std::path::Path;

fn load() -> (Config, GenConfig) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let cfg = Config::load_dir(&dir).unwrap();
    let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json")).unwrap())
        .unwrap();
    (cfg, gen)
}

fn base(seed: u64) -> MatchRecord {
    MatchRecord {
        seed,
        goals: [0; 2],
        shots: [0; 2],
        shots_on_target: [0; 2],
        xg: [0.0; 2],
        passes: [0; 2],
        passes_ok: [0; 2],
        set_piece_goals: [0; 2],
        fouls: [0; 2],
        yellows: [0; 2],
        reds: [0; 2],
        offsides: [0; 2],
        corners: [0; 2],
        home: None,
        pos: [0; 22],
        telemetry: Telemetry::new(),
    }
}

fn crafted() -> Vec<MatchRecord> {
    let mut a = base(1);
    a.goals = [2, 1];
    a.shots = [10, 8];
    a.shots_on_target = [4, 3];
    a.xg = [1.2, 0.8];
    a.passes = [400, 500];
    a.passes_ok = [300, 400];
    a.set_piece_goals = [1, 0];
    a.fouls = [10, 12];
    a.yellows = [2, 1];
    a.offsides = [1, 2];
    a.corners = [5, 4];
    a.home = Some(0);
    let mut b = base(2);
    b.goals = [1, 1];
    b.shots = [12, 6];
    b.shots_on_target = [3, 2];
    b.xg = [1.0, 0.4];
    b.passes = [480, 380];
    b.passes_ok = [420, 285];
    b.set_piece_goals = [0, 1];
    b.fouls = [11, 9];
    b.yellows = [2, 2];
    b.offsides = [2, 1];
    b.corners = [6, 5];
    b.home = Some(1);
    vec![a, b]
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} != {b}");
}

fn value(e: Option<Estimate>) -> f64 {
    e.expect("оценка есть").value
}

#[test]
fn mean_sd_ci_and_wilson() {
    let xs = [1.0, 2.0, 3.0];
    approx(mean(&xs), 2.0);
    approx(sample_sd(&xs), 1.0);
    approx(ci95(&xs), 1.96 / 3f64.sqrt());
    assert_eq!(mean(&[]), 0.0);
    assert_eq!(sample_sd(&[5.0]), 0.0);
    let (lo, hi) = wilson(0.5, 100);
    assert!(lo < 0.5 && hi > 0.5);
    approx(lo + hi, 1.0);
}

#[test]
fn each_metric_on_crafted_records() {
    let r = crafted();
    approx(value(aggregate::goals_per_match(&r)), 2.5);
    approx(value(aggregate::draw_share(&r)), 0.5);
    approx(value(aggregate::home_win_share(&r)), 0.5);
    approx(value(aggregate::shots_per_team(&r)), 9.0);
    approx(value(aggregate::shots_on_target_share(&r)), 12.0 / 36.0);
    approx(value(aggregate::xg_per_shot(&r)), 3.4 / 36.0);
    approx(value(aggregate::passes_per_team(&r)), 440.0);
    approx(
        value(aggregate::pass_accuracy(&r)),
        (700.0 / 900.0 + 705.0 / 860.0) / 2.0,
    );
    approx(value(aggregate::set_piece_goal_share(&r)), 5.0 / 12.0);
    approx(value(aggregate::fouls_per_match(&r)), 21.0);
    approx(value(aggregate::yellows_per_match(&r)), 3.5);
    approx(value(aggregate::offsides_per_match(&r)), 3.0);
    approx(value(aggregate::corners_per_match(&r)), 10.0);
    let mut no_home = crafted();
    for m in &mut no_home {
        m.home = None;
    }
    assert!(aggregate::home_win_share(&no_home).is_none());
    assert!(aggregate::estimate("unknown", &r).is_none());
}

#[test]
fn targets_parse_and_boundaries() {
    let t = Targets::embedded().unwrap();
    assert_eq!(t.aggregates.len(), 13);
    assert!(t.get("goals_per_match").is_some());
    assert_eq!(status(1.0, 2.0, 1.0), Status::Ok);
    assert_eq!(status(1.0, 2.0, 2.0), Status::Ok);
    assert_eq!(status(1.0, 2.0, 0.9), Status::Low);
    assert_eq!(status(1.0, 2.0, 2.1), Status::High);
}

#[test]
fn targets_reject_malformed() {
    let unknown = r#"{"aggregates":[{"id":"x","label":"x","lo":1.0,"hi":2.0,"e":1}]}"#;
    assert!(Targets::from_json(unknown).is_err());
    let bad_range = r#"{"aggregates":[{"id":"x","label":"x","lo":2.0,"hi":2.0}]}"#;
    assert!(Targets::from_json(bad_range).is_err());
    let duplicate = r#"{"aggregates":[
        {"id":"x","label":"x","lo":1.0,"hi":2.0},
        {"id":"x","label":"y","lo":1.0,"hi":2.0}]}"#;
    assert!(Targets::from_json(duplicate).is_err());
}

#[test]
fn batch_is_independent_of_threads_and_repeatable() {
    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 8,
        seed0: 42,
        ..BatchSpec::default()
    };
    let one = run_batch(&spec, &cfg, &gen, &cfg.formations, 1).unwrap();
    let four = run_batch(&spec, &cfg, &gen, &cfg.formations, 4).unwrap();
    let again = run_batch(&spec, &cfg, &gen, &cfg.formations, 2).unwrap();
    assert_eq!(one, four);
    assert_eq!(one, again);
    let other = BatchSpec {
        seed0: 43,
        ..spec.clone()
    };
    assert_ne!(
        one,
        run_batch(&other, &cfg, &gen, &cfg.formations, 2).unwrap()
    );
}

#[test]
fn home_mode_marks_expected_teams() {
    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 8,
        seed0: 7,
        home: HomeMode::Alternate,
        ..BatchSpec::default()
    };
    let r = run_batch(&spec, &cfg, &gen, &cfg.formations, 2).unwrap();
    for (i, m) in r.iter().enumerate() {
        assert_eq!(m.home, Some((i % 2) as u8));
    }
    let none = BatchSpec {
        home: HomeMode::None,
        ..spec
    };
    let r = run_batch(&none, &cfg, &gen, &cfg.formations, 2).unwrap();
    assert!(r.iter().all(|m| m.home.is_none()));
}

#[test]
fn throughput_smoke() {
    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 16,
        seed0: 100,
        ..BatchSpec::default()
    };
    let start = std::time::Instant::now();
    let r = run_batch(&spec, &cfg, &gen, &cfg.formations, 4).unwrap();
    assert_eq!(r.len(), 16);
    assert!(start.elapsed().as_secs() < 30, "16 матчей дольше 30 с");
}
