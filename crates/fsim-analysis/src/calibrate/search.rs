//! Цикл поиска, чекпоинты и файлы `data/calibration/` (`REQ-M8-001`).

use super::cmaes::{bound_penalty, clip_unit, CmaEs};

/// Вес квадратичного штрафа за выход из куба параметров: порядка самой цели (десятки), а не
/// штрафа за негодный конфиг (`cmaes.penalty`), иначе любой выход за границу забивает цель.
const BOUND_WEIGHT: f64 = 50.0;
use super::config::Calibration;
use super::driver::{initial_norm, Evaluator};
use super::objective::Breakdown;
use super::output::{open_history, write_best, write_state, Checkpoint, State};
use std::fs;
use std::io::Write;
use std::path::Path;
use std::time::Instant;

/// Итог поиска для таблицы «базовая линия — лучшее».
pub struct SearchReport {
    pub initial: Vec<f64>,
    pub best: Vec<f64>,
    pub baseline_train: f64,
    pub best_train: f64,
    pub baseline_holdout: f64,
    pub best_holdout: f64,
    pub generations: u64,
}

/// Запустить или продолжить поиск и писать чекпоинты после каждого поколения.
pub fn run_search(
    calib: &Calibration,
    base_dir: &Path,
    out_dir: &Path,
    max_generations: usize,
    resume: bool,
    threads: usize,
) -> Result<SearchReport, String> {
    fs::create_dir_all(out_dir).map_err(|e| format!("{}: {e}", out_dir.display()))?;
    let evaluator = Evaluator::new(calib, base_dir, threads)?;
    let initial = initial_norm(calib, base_dir)?;
    let mut state = load_state(calib, &initial, out_dir, resume, &evaluator)?;
    let mut history = open_history(out_dir)?;
    while state.cmaes.generation < max_generations as u64 {
        step(calib, &evaluator, out_dir, &mut state, &mut history)?;
    }
    let report = finish(calib, &evaluator, out_dir, &state)?;
    Ok(report)
}

fn load_state(
    calib: &Calibration,
    initial: &[f64],
    out_dir: &Path,
    resume: bool,
    evaluator: &Evaluator<'_>,
) -> Result<State, String> {
    if resume {
        let text = fs::read_to_string(out_dir.join("state.json"))
            .map_err(|e| format!("state.json для --resume: {e}"))?;
        let cp: Checkpoint = serde_json::from_str(&text).map_err(|e| format!("state.json: {e}"))?;
        if cp.cmaes.n != calib.params.len() {
            return Err("state.json: другое число параметров".into());
        }
        return Ok(State {
            cmaes: cp.cmaes,
            initial: cp.initial,
            best_values: cp.best_values,
            best_total: cp.best_total,
            holdout_values: cp.holdout_values,
            holdout_total: cp.holdout_total,
            holdout_breakdown: cp.holdout_breakdown,
            best_breakdown: cp.best_breakdown,
            holdout_checked: cp.holdout_checked,
        });
    }
    let cmaes = CmaEs::new(
        initial,
        calib.cmaes.population,
        calib.cmaes.sigma0,
        calib.cmaes.seed,
    );
    let best = evaluator.evaluate(initial, 0);
    Ok(State {
        cmaes,
        initial: initial.to_vec(),
        best_values: initial.to_vec(),
        best_total: best.total,
        best_breakdown: best,
        holdout_values: initial.to_vec(),
        holdout_total: calib.cmaes.penalty,
        holdout_breakdown: Breakdown::penalty(calib.cmaes.penalty),
        holdout_checked: false,
    })
}

fn step(
    calib: &Calibration,
    evaluator: &Evaluator<'_>,
    out_dir: &Path,
    state: &mut State,
    history: &mut fs::File,
) -> Result<(), String> {
    let started = Instant::now();
    let generation = state.cmaes.generation;
    let raw = state.cmaes.ask();
    let mut totals = Vec::with_capacity(raw.len());
    let mut candidates = Vec::with_capacity(raw.len());
    let mut breakdowns = Vec::with_capacity(raw.len());
    for r in &raw {
        let clipped = clip_unit(r);
        let mut b = evaluator.evaluate(&clipped, generation);
        let penalty = bound_penalty(r, &clipped, BOUND_WEIGHT);
        if penalty > 0.0 {
            b.total += penalty;
            b.parts.push(super::objective::Part {
                name: "bounds".into(),
                value: penalty,
            });
        }
        totals.push(b.total);
        candidates.push(clipped.clone());
        breakdowns.push(b);
    }
    state.cmaes.tell(&totals);
    let best = best_index(&totals);
    if totals[best] < state.best_total {
        state.best_total = totals[best];
        state.best_values = candidates[best].clone();
        state.best_breakdown = breakdowns[best].clone();
    }
    let median = median(&totals);
    let elapsed = started.elapsed().as_secs_f64();
    let gen = state.cmaes.generation;
    let holdout = holdout_line(calib, evaluator, state, gen)?;
    println!(
        "поколение {gen}: best {:.6} median {:.6} sigma {:.6}, {:.2} с",
        state.best_total, median, state.cmaes.sigma, elapsed
    );
    writeln!(
        history,
        "{gen},{:.6},{median:.6},{:.6},{elapsed:.3},{holdout}",
        state.best_total, state.cmaes.sigma
    )
    .map_err(|e| format!("history.csv: {e}"))?;
    write_state(out_dir, state)?;
    write_best(calib, out_dir, state)?;
    Ok(())
}

fn holdout_line(
    calib: &Calibration,
    evaluator: &Evaluator<'_>,
    state: &mut State,
    gen: u64,
) -> Result<String, String> {
    if !gen.is_multiple_of(calib.holdout.every as u64) {
        return Ok(String::new());
    }
    let best = evaluator.evaluate_holdout(&state.best_values);
    let initial = evaluator.evaluate_holdout(&state.initial);
    let (best_total, initial_total) = (best.total, initial.total);
    state.holdout_checked = true;
    if best.total < state.holdout_total {
        state.holdout_total = best.total;
        state.holdout_values = state.best_values.clone();
        state.holdout_breakdown = best;
    }
    if initial.total < state.holdout_total {
        state.holdout_total = initial.total;
        state.holdout_values = state.initial.clone();
        state.holdout_breakdown = initial;
    }
    println!("  holdout {gen}: best {best_total:.6}, initial {initial_total:.6}");
    Ok(format!("{best_total:.6},{initial_total:.6}"))
}

fn finish(
    calib: &Calibration,
    evaluator: &Evaluator<'_>,
    out_dir: &Path,
    state: &State,
) -> Result<SearchReport, String> {
    let final_best = evaluator.evaluate_holdout(&state.best_values);
    let final_initial = evaluator.evaluate_holdout(&state.initial);
    let mut holdout_values = state.holdout_values.clone();
    let mut holdout_total = state.holdout_total;
    let mut holdout_breakdown = state.holdout_breakdown.clone();
    if final_best.total < holdout_total {
        holdout_total = final_best.total;
        holdout_values = state.best_values.clone();
        holdout_breakdown = final_best.clone();
    }
    if final_initial.total < holdout_total {
        holdout_total = final_initial.total;
        holdout_values = state.initial.clone();
        holdout_breakdown = final_initial.clone();
    }
    println!(
        "  holdout конец: best {:.6}, initial {:.6}",
        final_best.total, final_initial.total
    );
    let baseline_train = evaluator.evaluate(&state.initial, 0).total;
    let best_train = evaluator.evaluate(&holdout_values, 0).total;
    let final_state = State {
        cmaes: state.cmaes.clone(),
        initial: state.initial.clone(),
        best_values: state.best_values.clone(),
        best_total: state.best_total,
        holdout_values: holdout_values.clone(),
        holdout_total,
        holdout_breakdown,
        best_breakdown: state.best_breakdown.clone(),
        holdout_checked: true,
    };
    write_state(out_dir, &final_state)?;
    write_best(calib, out_dir, &final_state)?;
    Ok(SearchReport {
        initial: state.initial.clone(),
        best: holdout_values,
        baseline_train,
        best_train,
        baseline_holdout: final_initial.total,
        best_holdout: holdout_total,
        generations: state.cmaes.generation,
    })
}

fn best_index(f: &[f64]) -> usize {
    let mut best = 0;
    for i in 1..f.len() {
        if f[i] < f[best] {
            best = i;
        }
    }
    best
}

fn median(f: &[f64]) -> f64 {
    let mut sorted = f.to_vec();
    sorted.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    let n = sorted.len();
    if n % 2 == 1 {
        sorted[n / 2]
    } else {
        0.5 * (sorted[n / 2 - 1] + sorted[n / 2])
    }
}
