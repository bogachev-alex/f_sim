//! Калибровка: CMA-ES, наложение, цель, конфиг и сквозной прогон (`REQ-M8-001`).

use fsim_analysis::calibrate::cmaes::CmaEs;
use fsim_analysis::calibrate::config::{Calibration, Param};
use fsim_analysis::calibrate::objective::objective;
use fsim_analysis::calibrate::params::OverlaySource;
use fsim_analysis::calibrate::Evaluator;
use fsim_analysis::targets::Status;
use fsim_analysis::validation::{
    AggRow, DistRow, OrderRow, PathRow, PathStatus, RangeRow, Validation,
};
use fsim_core::config::ConfigSource;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn config_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config")
}

struct Temp(PathBuf);

impl Drop for Temp {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

static COUNTER: AtomicUsize = AtomicUsize::new(0);

fn temp() -> Temp {
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("fsim-calibrate-{}-{n}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    Temp(dir)
}

fn sphere(x: &[f64]) -> f64 {
    x.iter().map(|v| (v - 0.3) * (v - 0.3)).sum()
}

fn rosen_scaled(x: &[f64]) -> f64 {
    let y: Vec<f64> = x.iter().map(|v| 4.0 * v - 2.0).collect();
    (0..y.len() - 1)
        .map(|i| 100.0 * (y[i + 1] - y[i] * y[i]).powi(2) + (1.0 - y[i]).powi(2))
        .sum()
}

fn history(seed: u64) -> Vec<f64> {
    let mut es = CmaEs::new(&[0.8; 5], 10, 0.25, seed);
    let mut out = Vec::new();
    for _ in 0..30 {
        let xs = es.ask();
        let f: Vec<f64> = xs.iter().map(|x| sphere(x)).collect();
        out.push(f.iter().copied().fold(f64::INFINITY, f64::min));
        es.tell(&f);
    }
    out
}

#[test]
fn cmaes_sphere_and_rosenbrock() {
    let mut es = CmaEs::new(&[0.8; 5], 10, 0.25, 7);
    for _ in 0..150 {
        let xs = es.ask();
        let f: Vec<f64> = xs.iter().map(|x| sphere(x)).collect();
        es.tell(&f);
    }
    assert!(sphere(&es.mean) < 1e-8, "sphere: {}", sphere(&es.mean));

    let mut es = CmaEs::new(&[0.5; 4], 12, 0.3, 11);
    let mut best = f64::INFINITY;
    for _ in 0..400 {
        let xs = es.ask();
        let f: Vec<f64> = xs.iter().map(|x| rosen_scaled(x)).collect();
        best = best.min(f.iter().copied().fold(f64::INFINITY, f64::min));
        es.tell(&f);
    }
    assert!(best < 1e-3, "rosenbrock: {best}");
}

#[test]
fn cmaes_is_deterministic_per_seed() {
    assert_eq!(history(42), history(42));
    assert_ne!(history(42), history(43));
}

#[test]
fn bounds_are_clipped_and_penalised() {
    use fsim_analysis::calibrate::{bound_penalty, clip_unit};
    let raw = [-0.5, 1.5, 0.5];
    let clipped = clip_unit(&raw);
    assert_eq!(clipped, vec![0.0, 1.0, 0.5]);
    assert!((bound_penalty(&raw, &clipped, 100.0) - 50.0).abs() < 1e-12);
    assert_eq!(bound_penalty(&clipped, &clipped, 100.0), 0.0);
}

#[test]
fn overlay_patches_nested_and_array_values_without_touching_base() {
    let dir = temp();
    let file = dir.0.join("x.json");
    let base = r#"{"a":{"b":1.0},"arr":[1.0,2.0]}"#;
    std::fs::write(&file, base).unwrap();
    let params = vec![
        Param {
            file: "x".into(),
            path: "a.b".into(),
            lo: 0.0,
            hi: 10.0,
        },
        Param {
            file: "x".into(),
            path: "arr.1".into(),
            lo: 0.0,
            hi: 10.0,
        },
    ];
    let src = OverlaySource::from_values(&dir.0, &params, &[3.5, 9.0]).unwrap();
    let text = src.read("x.json").unwrap();
    let v: Value = serde_json::from_str(&text).unwrap();
    assert_eq!(v["a"]["b"], 3.5);
    assert_eq!(v["arr"][1], 9.0);
    assert_eq!(std::fs::read_to_string(&file).unwrap(), base);

    let bad = vec![Param {
        file: "x".into(),
        path: "a.missing".into(),
        lo: 0.0,
        hi: 1.0,
    }];
    let src = OverlaySource::from_values(&dir.0, &bad, &[0.5]).unwrap();
    let err = src.read("x.json").unwrap_err().to_string();
    assert!(err.contains("missing"), "{err}");
}

#[test]
fn overlay_engine_accepts_wide_value_and_rejects_out_of_range() {
    let dir = config_dir();
    let wide = vec![Param {
        file: "decision".into(),
        path: "pass.angle_sigma_worst_deg".into(),
        lo: 2.0,
        hi: 12.0,
    }];
    let src = OverlaySource::from_values(&dir, &wide, &[20.0]).unwrap();
    assert!(src.build_config().is_ok());

    let calib = Calibration::from_json(
        r#"{
          "params":[{"file":"decision","path":"utility.risk_weight","lo":0,"hi":10}],
          "pairs":[["balanced","balanced"]],
          "eval":{"matches_per_pair":1,"seed0":1,"seed_stride":10,"home":"none"},
          "weights":{"aggregates":1,"distributions":1,"ranges":1,"orderings":1,
                     "pathologies":1,"centre_pull":0},
          "cmaes":{"population":4,"sigma0":0.2,"max_generations":1,"seed":1,"penalty":777},
          "holdout":{"seed0":2,"matches_per_pair":1,"every":1}
        }"#,
    )
    .unwrap();
    let ev = Evaluator::new(&calib, &dir, 1).unwrap();
    let b = ev.evaluate(&[0.9], 0);
    assert_eq!(b.total, 777.0);
    assert_eq!(b.part("penalty"), 777.0);
}

fn empty_validation() -> Validation {
    Validation {
        aggregates: Vec::new(),
        distributions: Vec::new(),
        ranges: Vec::new(),
        physics: Vec::new(),
        orderings: Vec::new(),
        pathologies: Vec::new(),
        deviations: Vec::new(),
    }
}

fn agg(id: &str, lo: f64, hi: f64, value: f64) -> AggRow {
    AggRow {
        id: id.into(),
        label: id.into(),
        lo,
        hi,
        value: Some(value),
        ci: None,
        status: Some(Status::High),
    }
}

#[test]
fn objective_uses_log_ratio_terms_and_weights() {
    let mut v = empty_validation();
    v.aggregates.push(agg("out", 10.0, 11.0, 12.0));
    v.aggregates.push(agg("in", 10.0, 11.0, 10.5));
    v.ranges.push(RangeRow {
        id: "r".into(),
        label: "r".into(),
        lo: 6.0,
        hi: 8.0,
        value: Some(5.0),
        status: Some(Status::Low),
    });
    v.distributions.push(DistRow {
        id: "d".into(),
        label: "d".into(),
        bins: vec![],
        actual: vec![],
        reference: vec![],
        ks: 0.3,
        w1: 0.0,
        max_ks: 0.2,
        status: Status::High,
    });
    v.orderings.push(OrderRow {
        id: "o".into(),
        label: "o".into(),
        ok: false,
    });
    v.pathologies.push(PathRow {
        id: "p".into(),
        label: "p".into(),
        value: 12.0,
        max: 10.0,
        status: PathStatus::Red,
    });
    let weights = fsim_analysis::calibrate::Weights {
        aggregates: 1.0,
        distributions: 2.0,
        ranges: 3.0,
        orderings: 4.0,
        pathologies: 5.0,
        centre_pull: 6.0,
        aggregate_boost: Default::default(),
    };
    let b = objective(&v, &weights);
    let agg_want = (12.0f64 / 11.0).log2();
    let range_want = (6.0f64 / 5.0).log2();
    let dist_want = 1.5f64.ln_1p() * 0.0 + (1.0 + 0.5f64).ln();
    let centre =
        (12.0f64 / 10.5).log2().abs() + (10.5f64 / 10.5).log2().abs() + (5.0f64 / 7.0).log2().abs();
    let want = agg_want
        + 2.0 * dist_want
        + 3.0 * range_want
        + 4.0 * 2.0f64.ln()
        + 5.0 * 0.2
        + 6.0 * centre;
    assert!((b.total - want).abs() < 1e-12, "{} vs {want}", b.total);
    assert!((b.part("aggregates") - agg_want).abs() < 1e-12);
    assert!((b.part("centre_pull") - 6.0 * centre).abs() < 1e-12);
}
