//! Распределения, цели и диапазоны валидации (`REQ-M7-004`).

use fsim_analysis::record::MatchRecord;
use fsim_analysis::targets::{DistTarget, RangeTarget, Status, Targets};
use fsim_analysis::validation::dist::{ks, normalise, w1};
use fsim_analysis::validation::{merged_telemetry, validate};
use fsim_core::telemetry::Telemetry;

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

#[test]
fn distance_helpers() {
    let a = [0.5, 0.5, 0.0];
    assert_eq!(ks(&a, &a), 0.0);
    assert_eq!(w1(&a, &a), 0.0);
    let b = [1.0, 0.0, 0.0];
    let c = [0.0, 0.0, 1.0];
    assert!((ks(&b, &c) - 1.0).abs() < 1e-12);
    assert!((w1(&b, &c) - 2.0).abs() < 1e-12);
    let x = [0.2, 0.8];
    let y = [0.5, 0.5];
    assert!((ks(&x, &y) - 0.3).abs() < 1e-12);
    assert!((w1(&x, &y) - 0.3).abs() < 1e-12);
    assert_eq!(normalise(&[1.0, 3.0]), vec![0.25, 0.75]);
    assert_eq!(normalise(&[0.0, 0.0]), vec![0.0, 0.0]);
}

fn goals_dist() -> DistTarget {
    DistTarget {
        id: "total_goals".into(),
        label: "голы".into(),
        bins: ["0", "1", "2", "3", "4", "5+"]
            .iter()
            .map(|s| s.to_string())
            .collect(),
        reference: vec![0.25, 0.125, 0.125, 0.25, 0.125, 0.125],
        max_ks: 0.02,
    }
}

fn targets_only(distributions: Vec<DistTarget>) -> Targets {
    Targets {
        note: String::new(),
        aggregates: Vec::new(),
        distributions,
        ranges: Vec::new(),
        orderings: Vec::new(),
        pathologies: Vec::new(),
    }
}

#[test]
fn reference_shaped_batch_is_ok_and_shift_fails() {
    let goals = [0, 0, 1, 2, 3, 3, 4, 5];
    let mut recs: Vec<MatchRecord> = goals
        .iter()
        .enumerate()
        .map(|(i, g)| {
            let mut r = base(i as u64);
            r.goals = [*g, 0];
            r
        })
        .collect();
    let t = targets_only(vec![goals_dist()]);
    let v = validate(&recs, &t);
    assert_eq!(v.distributions[0].status, Status::Ok);
    assert_eq!(v.distributions[0].ks, 0.0);
    assert!(v.deviations.is_empty());

    recs[0].goals = [5, 0];
    let v = validate(&recs, &t);
    assert_ne!(v.distributions[0].status, Status::Ok);
    assert!(!v.deviations.is_empty());
}

#[test]
fn targets_new_sections_parse_and_reject_malformed() {
    let t = Targets::embedded().unwrap();
    assert_eq!(t.distributions.len(), 6);
    assert_eq!(t.ranges.len(), 7);
    assert_eq!(t.orderings.len(), 3);
    assert_eq!(t.pathologies.len(), 9);
    for d in &t.distributions {
        let sum: f64 = d.reference.iter().sum();
        assert!((sum - 1.0).abs() < 1e-6, "{}: {sum}", d.id);
    }
    let mut v = serde_json::to_value(&t).unwrap();
    v["distributions"][0]["unknown"] = serde_json::json!(1);
    assert!(Targets::from_json(&v.to_string()).is_err());
    let mut v = serde_json::to_value(&t).unwrap();
    v["ranges"][0]["lo"] = v["ranges"][0]["hi"].clone();
    assert!(Targets::from_json(&v.to_string()).is_err());
    let mut v = serde_json::to_value(&t).unwrap();
    v["distributions"][0]["reference"][0] = serde_json::json!(0.9);
    assert!(Targets::from_json(&v.to_string()).is_err());
}

#[test]
fn ranges_compute_from_telemetry() {
    let mut r = base(1);
    r.telemetry.shot_zone = [[10, 30, 10], [5, 35, 10]];
    r.telemetry.poss_shot_end = [5, 5];
    r.telemetry.poss_passes_hist = [[40; 11]; 2];
    let t = Targets {
        note: String::new(),
        aggregates: Vec::new(),
        distributions: Vec::new(),
        ranges: vec![
            RangeTarget {
                id: "shots_in_box_share".into(),
                label: "box".into(),
                lo: 0.8,
                hi: 0.85,
            },
            RangeTarget {
                id: "possession_shot_end_share".into(),
                label: "poss".into(),
                lo: 0.08,
                hi: 0.12,
            },
        ],
        orderings: Vec::new(),
        pathologies: Vec::new(),
    };
    let v = validate(&[r], &t);
    assert!((v.ranges[0].value.unwrap() - 0.8).abs() < 1e-12);
    assert!((v.ranges[1].value.unwrap() - 10.0 / 890.0).abs() < 1e-12);
    assert_eq!(v.ranges[0].status, Some(Status::Ok));
    assert_eq!(v.ranges[1].status, Some(Status::Low));
}

#[test]
fn merged_telemetry_sums_counters_and_takes_max() {
    let mut a = base(1);
    a.telemetry.dist_m[0] = 100.0;
    a.telemetry.sprints[0] = 3;
    a.telemetry.max_speed_ms[0] = 8.0;
    let mut b = base(2);
    b.telemetry.dist_m[0] = 50.0;
    b.telemetry.sprints[0] = 2;
    b.telemetry.max_speed_ms[0] = 9.5;
    let tel = merged_telemetry(&[a, b]);
    assert_eq!(tel.dist_m[0], 150.0);
    assert_eq!(tel.sprints[0], 5);
    assert_eq!(tel.max_speed_ms[0], 9.5);
}
