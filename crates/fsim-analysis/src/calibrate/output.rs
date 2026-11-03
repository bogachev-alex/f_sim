//! Чекпоинты и файлы `data/calibration/` (`REQ-M8-001`).

use super::absolute;
use super::cmaes::CmaEs;
use super::config::Calibration;
use super::objective::Breakdown;
use serde::{Deserialize, Serialize};
use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};

/// Состояние для `--resume`.
#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Checkpoint {
    pub version: u32,
    pub cmaes: CmaEs,
    pub initial: Vec<f64>,
    pub best_values: Vec<f64>,
    pub best_total: f64,
    pub holdout_values: Vec<f64>,
    pub holdout_total: f64,
    pub holdout_breakdown: Breakdown,
    #[serde(default)]
    pub best_breakdown: Breakdown,
    #[serde(default)]
    pub holdout_checked: bool,
}

pub(crate) struct State {
    pub cmaes: CmaEs,
    pub initial: Vec<f64>,
    pub best_values: Vec<f64>,
    pub best_total: f64,
    pub holdout_values: Vec<f64>,
    pub holdout_total: f64,
    pub holdout_breakdown: Breakdown,
    pub best_breakdown: Breakdown,
    pub holdout_checked: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct ParameterValue {
    file: String,
    path: String,
    value: f64,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
struct BestFile {
    generation: u64,
    objective: Breakdown,
    holdout_objective: Option<f64>,
    params: Vec<ParameterValue>,
}

pub(crate) fn write_state(out_dir: &Path, state: &State) -> Result<(), String> {
    let cp = Checkpoint {
        version: 1,
        cmaes: state.cmaes.clone(),
        initial: state.initial.clone(),
        best_values: state.best_values.clone(),
        best_total: state.best_total,
        holdout_values: state.holdout_values.clone(),
        holdout_total: state.holdout_total,
        holdout_breakdown: state.holdout_breakdown.clone(),
        best_breakdown: state.best_breakdown.clone(),
        holdout_checked: state.holdout_checked,
    };
    let text = serde_json::to_string_pretty(&cp).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("state.json"), text).map_err(|e| format!("state.json: {e}"))
}

pub(crate) fn write_best(calib: &Calibration, out_dir: &Path, state: &State) -> Result<(), String> {
    let chosen = if state.holdout_checked {
        &state.holdout_values
    } else {
        &state.best_values
    };
    let objective = if state.holdout_checked {
        state.holdout_breakdown.clone()
    } else {
        state.best_breakdown.clone()
    };
    let params = calib
        .params
        .iter()
        .zip(absolute(calib, chosen))
        .map(|(p, value)| ParameterValue {
            file: p.file.clone(),
            path: p.path.clone(),
            value,
        })
        .collect();
    let best = BestFile {
        generation: state.cmaes.generation,
        objective,
        holdout_objective: state.holdout_checked.then_some(state.holdout_total),
        params,
    };
    let text = serde_json::to_string_pretty(&best).map_err(|e| e.to_string())?;
    fs::write(out_dir.join("best.json"), text).map_err(|e| format!("best.json: {e}"))
}

pub(crate) fn open_history(out_dir: &Path) -> Result<fs::File, String> {
    let path: PathBuf = out_dir.join("history.csv");
    let fresh = !path.exists() || fs::metadata(&path).map(|m| m.len() == 0).unwrap_or(true);
    let mut file = OpenOptions::new()
        .create(true)
        .append(true)
        .open(&path)
        .map_err(|e| format!("history.csv: {e}"))?;
    if fresh {
        writeln!(
            file,
            "generation,best,median,sigma,elapsed_s,holdout_best,holdout_initial"
        )
        .map_err(|e| format!("history.csv: {e}"))?;
    }
    Ok(file)
}
