//! Физика по позициям, порядки и патологии валидации (`REQ-M7-004`).

use fsim_analysis::record::MatchRecord;
use fsim_analysis::runner::{run_batch, BatchSpec};
use fsim_analysis::targets::{OrderTarget, Targets};
use fsim_analysis::validation::{validate, PathStatus};
use fsim_core::config::Config;
use fsim_core::data::Position;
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

fn positions() -> [u8; 22] {
    let starters = [
        Position::GK,
        Position::CB,
        Position::CB,
        Position::FB,
        Position::WB,
        Position::DM,
        Position::CM,
        Position::AM,
        Position::W,
        Position::ST,
        Position::ST,
    ];
    let mut out = [0u8; 22];
    for team in 0..2 {
        for (slot, p) in starters.iter().enumerate() {
            out[team * 11 + slot] = *p as u8;
        }
    }
    out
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
        pos: positions(),
        telemetry: Telemetry::new(),
    }
}

fn targets_only(orders: Vec<OrderTarget>) -> Targets {
    Targets {
        note: String::new(),
        aggregates: Vec::new(),
        distributions: Vec::new(),
        ranges: Vec::new(),
        orderings: orders,
        pathologies: Vec::new(),
    }
}

fn physics_records(cb_m: f32, cm_m: f32) -> Vec<MatchRecord> {
    let pos = positions();
    let mut r = base(1);
    for (i, &p) in pos.iter().enumerate() {
        let p = Position::ALL[p as usize];
        r.telemetry.dist_m[i] = match p {
            Position::CB => cb_m,
            Position::DM | Position::CM => cm_m,
            _ => 11_000.0,
        };
        r.telemetry.sprints[i] = 20;
        r.telemetry.max_speed_ms[i] = 9.0;
    }
    vec![r]
}

#[test]
fn physics_rows_and_orderings_follow_positions() {
    let orders = vec![
        OrderTarget {
            id: "cm_more_than_cb".into(),
            label: "cm".into(),
        },
        OrderTarget {
            id: "cb_least".into(),
            label: "cb".into(),
        },
    ];
    let t = targets_only(orders);
    let v = validate(&physics_records(10_000.0, 11_500.0), &t);
    assert!(v.orderings.iter().all(|o| o.ok));
    let cb = v.physics.iter().find(|r| r.group == "CB").unwrap();
    assert!((cb.dist_km - 10.0).abs() < 1e-9);
    assert!((cb.sprints - 20.0).abs() < 1e-9);

    let v = validate(&physics_records(13_000.0, 10_000.0), &t);
    assert!(v.orderings.iter().all(|o| !o.ok));
    assert_eq!(v.deviations.len(), 2);
}

fn path_targets() -> Targets {
    let embedded = Targets::embedded().unwrap();
    Targets {
        note: String::new(),
        aggregates: Vec::new(),
        distributions: Vec::new(),
        ranges: Vec::new(),
        orderings: Vec::new(),
        pathologies: embedded.pathologies,
    }
}

fn path_record(above: bool) -> MatchRecord {
    let mut r = base(1);
    r.goals = [1, 0];
    let p = &mut r.telemetry.pathology;
    p.jitter_reversals = [5, if above { 6 } else { 5 }];
    p.jitter_samples = [50, 50];
    p.swarm_sum = if above { 8 } else { 7 };
    p.swarm_samples = 2;
    p.max_pingpong = if above { 9 } else { 8 };
    p.max_stuck_s = if above { 8.1 } else { 8.0 };
    p.empty_box_hits = [if above { 26 } else { 25 }, 0];
    p.empty_box_samples = [50, 50];
    p.goals_without_shot = u32::from(above);
    p.keeper_far_samples = [if above { 3 } else { 2 }, 0];
    p.keeper_samples = [50, 50];
    p.long_pass_ok = [if above { 76 } else { 75 }, 0];
    p.long_pass_att = [50, 50];
    p.stretch_run_max_s = [[0.0, if above { 10.1 } else { 10.0 }, 0.0], [0.0; 3]];
    r
}

#[test]
fn each_pathology_threshold_flips_at_max() {
    let t = path_targets();
    let exact = validate(&[path_record(false)], &t);
    assert_eq!(exact.pathologies.len(), t.pathologies.len());
    assert!(exact.pathologies.iter().all(|p| p.status == PathStatus::Ok));
    let above = validate(&[path_record(true)], &t);
    assert!(above
        .pathologies
        .iter()
        .all(|p| p.status == PathStatus::Red));
    assert_eq!(above.deviations.len(), t.pathologies.len());
}

#[test]
fn real_batch_validates_deterministically_across_threads() {
    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 8,
        seed0: 77,
        ..BatchSpec::default()
    };
    let one = run_batch(&spec, &cfg, &gen, &cfg.formations, 1).unwrap();
    let four = run_batch(&spec, &cfg, &gen, &cfg.formations, 4).unwrap();
    let t = Targets::embedded().unwrap();
    let a = validate(&one, &t);
    let b = validate(&four, &t);
    assert_eq!(a, b);
    assert_eq!(
        serde_json::to_string(&a).unwrap(),
        serde_json::to_string(&b).unwrap()
    );
}
