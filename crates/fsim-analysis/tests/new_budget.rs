//! Бюджеты производительности: проекция, регрессия, базовая линия (`REQ-M7-007`).

use fsim_analysis::budget::{
    best_baseline, best_of, compare, measure_batch, per_core_s, projected_min, read_baseline,
    regressions, time_batch, write_baseline, Baseline,
};
use fsim_analysis::runner::BatchSpec;
use fsim_core::config::Config;
use fsim_gen::GenConfig;
use std::path::{Path, PathBuf};

fn load() -> (Config, GenConfig) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let cfg = Config::load_dir(&dir).unwrap();
    let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json")).unwrap())
        .unwrap();
    (cfg, gen)
}

fn temp_dir(tag: &str) -> PathBuf {
    let nanos = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_nanos();
    let dir =
        std::env::temp_dir().join(format!("fsim-budget-{tag}-{}-{nanos}", std::process::id()));
    std::fs::create_dir_all(&dir).unwrap();
    dir
}

fn approx(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-9, "{a} != {b}");
}

#[test]
fn projection_hand_computed() {
    // 48 матчей за 12 с на 8 потоках: 2 с на матч на ядро.
    approx(per_core_s(48, 12.0, 8), 2.0);
    // 10000 матчей на 8 ядрах: 10000 * 2 / 8 / 60 мин.
    approx(
        projected_min(48, 12.0, 8, 10_000, 8),
        10_000.0 * 2.0 / 8.0 / 60.0,
    );
    // Ровно 8 ядер по 1 мин на матч: 60000 матчей = 1000 мин.
    approx(projected_min(8, 8.0, 8, 60_000, 8), 1000.0);
}

#[test]
fn projection_monotone_in_elapsed() {
    let slow = projected_min(48, 20.0, 8, 10_000, 8);
    let fast = projected_min(48, 10.0, 8, 10_000, 8);
    assert!(slow > fast);
    assert!(fast > 0.0);
}

#[test]
fn projection_normalises_threads() {
    // Одинаковое время на матч на ядро при пропорциональном стенном времени.
    approx(per_core_s(8, 4.0, 2), 1.0);
    approx(per_core_s(8, 1.0, 8), 1.0);
    approx(
        projected_min(8, 4.0, 2, 100, 4),
        projected_min(8, 1.0, 8, 100, 4),
    );
    // Вырожденные входы не паникуют.
    approx(per_core_s(0, 1.0, 4), 0.0);
    approx(per_core_s(4, 1.0, 0), 0.0);
}

#[test]
fn regression_thresholds() {
    let within = compare(2.0, 2.1, 10.0);
    assert!(!within.failed);
    approx(within.pct, 5.0);

    let at = compare(2.0, 2.2, 10.0);
    assert!(!at.failed, "ровно на пороге — не регрессия");
    approx(at.pct, 10.0);

    let above = compare(2.0, 2.21, 10.0);
    assert!(above.failed);
    assert!(above.pct > 10.0);

    let improved = compare(2.0, 1.0, 10.0);
    assert!(!improved.failed);
    approx(improved.pct, -50.0);
}

#[test]
fn regression_zero_baseline() {
    let d = compare(0.0, 5.0, 10.0);
    assert!(!d.failed);
    approx(d.pct, 0.0);
    let missing = Baseline {
        full_match_s: 0.0,
        batch_core_s: 0.0,
    };
    let current = Baseline {
        full_match_s: 1.0,
        batch_core_s: 1.0,
    };
    assert!(regressions(&missing, &current, 10.0)
        .iter()
        .all(|d| !d.failed));
}

#[test]
fn regression_any_metric() {
    let baseline = Baseline {
        full_match_s: 1.0,
        batch_core_s: 1.0,
    };
    let current = Baseline {
        full_match_s: 1.01,
        batch_core_s: 1.5,
    };
    let ds = regressions(&baseline, &current, 10.0);
    assert!(!ds[0].failed);
    assert!(ds[1].failed);
}

#[test]
fn best_of_repeated_measures() {
    approx(best_of(&[3.0, 1.5, 2.0]), 1.5);
    approx(best_of(&[4.0]), 4.0);
    assert!(best_of(&[]).is_infinite());
    let a = Baseline {
        full_match_s: 1.0,
        batch_core_s: 2.0,
    };
    let b = Baseline {
        full_match_s: 0.9,
        batch_core_s: 2.5,
    };
    assert_eq!(
        best_baseline(&a, &b),
        Baseline {
            full_match_s: 0.9,
            batch_core_s: 2.0
        }
    );
}

#[test]
fn baseline_round_trip() {
    let dir = temp_dir("roundtrip");
    let path = dir.join("perf/baseline.json");
    let b = Baseline {
        full_match_s: 0.123,
        batch_core_s: 0.0456,
    };
    assert_eq!(read_baseline(&path).unwrap(), None);
    write_baseline(&path, &b).unwrap();
    assert_eq!(read_baseline(&path).unwrap(), Some(b));
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn baseline_malformed_is_clear() {
    let dir = temp_dir("malformed");
    let path = dir.join("baseline.json");
    std::fs::write(&path, "{ not a baseline }").unwrap();
    let err = read_baseline(&path).unwrap_err();
    assert!(err.contains("базовая линия"), "{err}");
    assert!(err.contains("baseline.json"), "{err}");
    std::fs::remove_dir_all(&dir).unwrap();
}

#[test]
fn tiny_batch_has_positive_per_core_time() {
    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 4,
        ..BatchSpec::default()
    };
    let timing = time_batch(&spec, &cfg, &gen, &cfg.formations, 2).unwrap();
    assert_eq!(timing.n, 4);
    assert!(timing.elapsed_s > 0.0);
    let t = timing.per_core_s();
    assert!(t.is_finite() && t > 0.0, "t = {t}");
    // Лучший из двух прогонов не дольше одиночного по построению.
    let best = measure_batch(&spec, &cfg, &gen, &cfg.formations, 2).unwrap();
    assert!(best.elapsed_s <= timing.elapsed_s * 3.0);
}

#[test]
fn wasm_budget_self_test() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let script = dir.join("scripts/wasm-budget.mjs");
    let status = std::process::Command::new("node")
        .arg(script)
        .arg("--self-test")
        .current_dir(dir)
        .status()
        .expect("node недоступен: нужен для проверки скрипта бюджета");
    assert!(status.success(), "wasm-budget --self-test вернул {status}");
}
