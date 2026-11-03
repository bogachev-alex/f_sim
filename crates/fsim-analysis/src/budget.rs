//! Бюджеты производительности: проекция пакета, регрессия и базовая линия (`REQ-M7-007`).

use crate::runner::{run_batch, BatchSpec};
use fsim_core::config::{Config, Formations};
use fsim_gen::GenConfig;
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::time::Instant;

/// Время на матч в пересчёте на одно ядро.
pub fn per_core_s(n: usize, elapsed_s: f64, threads: usize) -> f64 {
    if n == 0 || threads == 0 {
        return 0.0;
    }
    elapsed_s * threads as f64 / n as f64
}

/// Прогноз времени пакета `batch_matches` на `batch_cores` ядрах, минуты.
pub fn projected_min(
    n: usize,
    elapsed_s: f64,
    threads: usize,
    batch_matches: u32,
    batch_cores: u32,
) -> f64 {
    let t = per_core_s(n, elapsed_s, threads);
    batch_matches as f64 * t / batch_cores as f64 / 60.0
}

/// Число потоков для пакетного замера: `min(batch_cores, доступные ядра)`, не меньше 1.
pub fn available_threads(batch_cores: u32) -> usize {
    let cores = std::thread::available_parallelism()
        .map(|v| v.get())
        .unwrap_or(1);
    (batch_cores as usize).min(cores).max(1)
}

/// Минимум из замеров (лучший результат); пустой список даёт бесконечность.
pub fn best_of(values: &[f64]) -> f64 {
    values.iter().copied().fold(f64::INFINITY, f64::min)
}

/// Сравнение замера с базовой линией.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Delta {
    pub baseline: f64,
    pub current: f64,
    /// Отклонение в процентах; при нулевой базовой линии сравнение невозможно.
    pub pct: f64,
    pub failed: bool,
}

/// Отклонение `current` от `baseline`; регрессия — строго выше `limit_pct`.
///
/// Нулевая базовая линия считается несравнимой и не даёт провала.
pub fn compare(baseline: f64, current: f64, limit_pct: f64) -> Delta {
    if baseline <= 0.0 {
        return Delta {
            baseline,
            current,
            pct: 0.0,
            failed: false,
        };
    }
    let pct = (current - baseline) / baseline * 100.0;
    Delta {
        baseline,
        current,
        pct,
        failed: current > baseline * (1.0 + limit_pct / 100.0),
    }
}

/// Базовая линия бюджетов `data/perf/baseline.json`.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Baseline {
    pub full_match_s: f64,
    pub batch_core_s: f64,
}

/// Сравнить обе метрики; порядок — `full_match_s`, `batch_core_s`.
pub fn regressions(baseline: &Baseline, current: &Baseline, limit_pct: f64) -> [Delta; 2] {
    [
        compare(baseline.full_match_s, current.full_match_s, limit_pct),
        compare(baseline.batch_core_s, current.batch_core_s, limit_pct),
    ]
}

/// Поэлементный минимум двух замеров.
pub fn best_baseline(a: &Baseline, b: &Baseline) -> Baseline {
    Baseline {
        full_match_s: a.full_match_s.min(b.full_match_s),
        batch_core_s: a.batch_core_s.min(b.batch_core_s),
    }
}

/// Прочитать базовую линию; отсутствие файла — `None`.
pub fn read_baseline(path: &Path) -> Result<Option<Baseline>, String> {
    let json = match std::fs::read_to_string(path) {
        Ok(json) => json,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(format!("базовая линия {}: {e}", path.display())),
    };
    serde_json::from_str(&json)
        .map(Some)
        .map_err(|e| format!("базовая линия {}: {e}", path.display()))
}

/// Записать базовую линию, создав каталог при необходимости.
pub fn write_baseline(path: &Path, baseline: &Baseline) -> Result<(), String> {
    if let Some(dir) = path.parent() {
        if !dir.as_os_str().is_empty() {
            std::fs::create_dir_all(dir).map_err(|e| format!("каталог {}: {e}", dir.display()))?;
        }
    }
    let json = serde_json::to_string_pretty(baseline)
        .map_err(|e| format!("базовая линия {}: {e}", path.display()))?;
    std::fs::write(path, json + "\n").map_err(|e| format!("базовая линия {}: {e}", path.display()))
}

/// Один пакетный прогон с замером времени.
#[derive(Debug, Clone, Copy)]
pub struct BatchTiming {
    pub n: usize,
    pub threads: usize,
    pub elapsed_s: f64,
}

impl BatchTiming {
    /// Время на матч в пересчёте на одно ядро.
    pub fn per_core_s(&self) -> f64 {
        per_core_s(self.n, self.elapsed_s, self.threads)
    }

    /// Прогноз пакета из `config/perf.json`, минуты.
    pub fn projected_min(&self, batch_matches: u32, batch_cores: u32) -> f64 {
        projected_min(
            self.n,
            self.elapsed_s,
            self.threads,
            batch_matches,
            batch_cores,
        )
    }
}

/// Сыграть пакет и замерить стенное время.
pub fn time_batch(
    spec: &BatchSpec,
    cfg: &Config,
    gen_cfg: &GenConfig,
    formations: &Formations,
    threads: usize,
) -> Result<BatchTiming, String> {
    let threads = threads.max(1);
    let start = Instant::now();
    let records = run_batch(spec, cfg, gen_cfg, formations, threads)?;
    Ok(BatchTiming {
        n: records.len(),
        threads,
        elapsed_s: start.elapsed().as_secs_f64(),
    })
}

/// Лучший из двух пакетных прогонов (меньше шума).
pub fn measure_batch(
    spec: &BatchSpec,
    cfg: &Config,
    gen_cfg: &GenConfig,
    formations: &Formations,
    threads: usize,
) -> Result<BatchTiming, String> {
    let mut best = time_batch(spec, cfg, gen_cfg, formations, threads)?;
    let second = time_batch(spec, cfg, gen_cfg, formations, threads)?;
    if second.elapsed_s < best.elapsed_s {
        best = second;
    }
    Ok(best)
}
