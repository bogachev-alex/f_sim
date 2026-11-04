//! Сквозной прогон калибровки и чекпоинты (`REQ-M8-001`).

use fsim_analysis::calibrate::config::Calibration;
use fsim_analysis::calibrate::params::initial_values;
use fsim_analysis::calibrate::run_search;
use serde_json::Value;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

fn config_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config")
}

fn shipped() -> Calibration {
    Calibration::from_file(&config_dir().join("calibration.json")).unwrap()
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

#[test]
fn shipped_config_paths_exist_inside_ranges() {
    let calib = shipped();
    let values = initial_values(&calib, &config_dir()).unwrap();
    assert_eq!(values.len(), calib.params.len());
    for (p, v) in calib.params.iter().zip(values) {
        assert!(p.lo <= v && v <= p.hi, "{}:{} = {v}", p.file, p.path);
    }
    assert!(Calibration::from_json(
        &std::fs::read_to_string(config_dir().join("calibration.json")).unwrap()
    )
    .is_ok());
}

fn e2e_config() -> Calibration {
    let mut c = shipped();
    c.pairs = vec![["balanced".into(), "balanced".into()]];
    c.eval.matches_per_pair = 2;
    c.cmaes.population = 4;
    c.cmaes.max_generations = 1;
    c.cmaes.seed = 3;
    c.holdout.matches_per_pair = 2;
    c.holdout.every = 1;
    c
}

#[test]
fn end_to_end_writes_files_and_resume_continues() {
    let calib = e2e_config();
    let dir = config_dir();
    let out1 = temp();
    let report = run_search(&calib, &dir, &out1.0, 1, false, 2).unwrap();
    assert_eq!(report.generations, 1);
    for name in ["state.json", "best.json", "history.csv"] {
        assert!(out1.0.join(name).exists(), "{name}");
    }
    let history = std::fs::read_to_string(out1.0.join("history.csv")).unwrap();
    assert!(history.lines().count() >= 2);

    let out2 = temp();
    run_search(&calib, &dir, &out2.0, 1, false, 4).unwrap();
    for name in ["state.json", "best.json"] {
        assert_eq!(
            std::fs::read_to_string(out1.0.join(name)).unwrap(),
            std::fs::read_to_string(out2.0.join(name)).unwrap(),
            "{name}"
        );
    }
    assert_eq!(
        without_elapsed(&out1.0.join("history.csv")),
        without_elapsed(&out2.0.join("history.csv"))
    );

    run_search(&calib, &dir, &out2.0, 2, true, 4).unwrap();
    let state: Value =
        serde_json::from_str(&std::fs::read_to_string(out2.0.join("state.json")).unwrap()).unwrap();
    assert_eq!(state["cmaes"]["generation"], 2);
    let history = std::fs::read_to_string(out2.0.join("history.csv")).unwrap();
    assert_eq!(history.lines().count(), 3);
}

fn without_elapsed(path: &Path) -> String {
    std::fs::read_to_string(path)
        .unwrap()
        .lines()
        .map(|line| {
            let mut cols: Vec<&str> = line.split(',').collect();
            if cols.len() == 7 {
                cols.remove(4);
            }
            cols.join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
}
