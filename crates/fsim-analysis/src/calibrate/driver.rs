//! Оценка кандидатов на общих случайных числах (`REQ-M8-001`).

use super::config::{Calibration, Weights};
use super::objective::{objective, Breakdown};
use super::params::{initial_values, OverlaySource};
use crate::record::MatchRecord;
use crate::runner::{run_batch, BatchSpec, HomeMode, Tweak};
use crate::targets::Targets;
use crate::validation::{validate, Validation};
use fsim_gen::GenConfig;
use std::path::{Path, PathBuf};

/// Всё, что нужно для серии пакетов на одном конфиге.
pub struct Evaluator<'a> {
    pub calib: &'a Calibration,
    pub base_dir: PathBuf,
    pub gen_cfg: GenConfig,
    pub targets: Targets,
    pub threads: usize,
}

impl<'a> Evaluator<'a> {
    pub fn new(calib: &'a Calibration, base_dir: &Path, threads: usize) -> Result<Self, String> {
        let text = std::fs::read_to_string(base_dir.join("generator.json"))
            .map_err(|e| format!("generator.json: {e}"))?;
        let gen_cfg = GenConfig::from_json(&text).map_err(|e| e.to_string())?;
        let targets = Targets::embedded()?;
        Ok(Evaluator {
            calib,
            base_dir: base_dir.to_path_buf(),
            gen_cfg,
            targets,
            threads,
        })
    }

    fn home(&self) -> HomeMode {
        match self.calib.eval.home.as_str() {
            "none" => HomeMode::None,
            "A" => HomeMode::A,
            "B" => HomeMode::B,
            _ => HomeMode::Alternate,
        }
    }

    fn records(
        &self,
        values: &[f64],
        seed0: u64,
        matches: usize,
        stride: u64,
    ) -> Result<Vec<MatchRecord>, String> {
        let overlay = OverlaySource::from_normalised(&self.base_dir, &self.calib.params, values)?;
        let cfg = overlay.build_config()?;
        let mut all = Vec::with_capacity(matches * self.calib.pairs.len());
        for (i, pair) in self.calib.pairs.iter().enumerate() {
            let spec = BatchSpec {
                n: matches,
                seed0: seed0 + i as u64 * stride,
                style_a: pair[0].clone(),
                style_b: pair[1].clone(),
                formation_a: "4-3-3".into(),
                formation_b: "4-3-3".into(),
                quality: None,
                home: self.home(),
                coach: false,
                tweak: Tweak::default(),
            };
            let recs = run_batch(&spec, &cfg, &self.gen_cfg, &cfg.formations, self.threads)?;
            all.extend(recs);
        }
        Ok(all)
    }

    /// Валидация и цель для явного посева; ошибка конфига — не ошибка поиска.
    pub fn evaluate_validation(
        &self,
        values: &[f64],
        seed0: u64,
        matches: usize,
        stride: u64,
    ) -> Result<(Validation, Breakdown), String> {
        let recs = self.records(values, seed0, matches, stride)?;
        let v = validate(&recs, &self.targets);
        let b = objective(&v, &self.calib.weights);
        Ok((v, b))
    }

    /// Цель на обучающей выборке поколения `gen`.
    pub fn evaluate(&self, values: &[f64], gen: u64) -> Breakdown {
        let seed0 = self.calib.eval.seed0 + gen * 1000;
        self.evaluate_validation(
            values,
            seed0,
            self.calib.eval.matches_per_pair,
            self.calib.eval.seed_stride,
        )
        .map(|(_, b)| b)
        .unwrap_or_else(|e| {
            eprintln!("калибровка: кандидат не собран: {e}");
            Breakdown::penalty(self.calib.cmaes.penalty)
        })
    }

    /// Цель на отложенной выборке; посев не зависит от поколения.
    pub fn evaluate_holdout(&self, values: &[f64]) -> Breakdown {
        self.evaluate_validation(
            values,
            self.calib.holdout.seed0,
            self.calib.holdout.matches_per_pair,
            self.calib.eval.seed_stride,
        )
        .map(|(_, b)| b)
        .unwrap_or_else(|e| {
            eprintln!("калибровка: holdout не собран: {e}");
            Breakdown::penalty(self.calib.cmaes.penalty)
        })
    }
}

/// Начальная точка в нормированном `[0, 1]`.
pub fn initial_norm(calib: &Calibration, base_dir: &Path) -> Result<Vec<f64>, String> {
    let raw = initial_values(calib, base_dir)?;
    Ok(calib
        .params
        .iter()
        .zip(raw)
        .map(|(p, v)| p.norm(v))
        .collect())
}

/// Полные значения параметров из нормализованных.
pub fn absolute(calib: &Calibration, values: &[f64]) -> Vec<f64> {
    calib
        .params
        .iter()
        .zip(values)
        .map(|(p, &v)| p.denorm(v))
        .collect()
}

/// Печать таблицы агрегатов и разбивки цели.
pub fn print_eval(v: &Validation, b: &Breakdown, weights: &Weights) {
    println!("агрегаты:");
    for a in &v.aggregates {
        let value = a
            .value
            .map(|x| format!("{x:.3}"))
            .unwrap_or_else(|| "—".into());
        let status = a.status.map(|s| s.label()).unwrap_or("—");
        println!(
            "  {:<22} {value:>9}  [{:.2}, {:.2}]  {status}",
            a.id, a.lo, a.hi
        );
    }
    println!("цель: {:.6}", b.total);
    for p in &b.parts {
        println!("  {:<14} {:.6}", p.name, p.value);
    }
    println!(
        "веса: агрегаты {:.2}, распределения {:.2}, диапазоны {:.2}, порядки {:.2}, патологии {:.2}, центр {:.3}",
        weights.aggregates,
        weights.distributions,
        weights.ranges,
        weights.orderings,
        weights.pathologies,
        weights.centre_pull
    );
}
