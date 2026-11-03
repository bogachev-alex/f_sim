//! Распределения §2: факт из телеметрии, KS и W1 (`REQ-M7-004`).

use super::DistRow;
use crate::record::MatchRecord;
use crate::targets::{DistTarget, Status, Targets};
use fsim_core::telemetry::{Telemetry, GOAL_BUCKET_COUNT, PASS_LEN_BINS, POSS_PASS_BINS};

/// Корзины голов за матч: 0, 1, 2, 3, 4, 5+.
const TOTAL_GOALS_BINS: usize = 6;
/// Корзины голов по 15-минуткам: 90+ сливается с последней.
const PERIOD_BINS: usize = 6;
/// Группы длины паса: <15, 15–30, >=30 м.
const PASS_GROUPS: usize = 3;
/// Число границ групп длины паса: 5 и 10, 15, 20 и 30 м.
const PASS_EDGE_LOW: usize = 3;
const PASS_EDGE_MID: usize = 5;
/// Корзины передач во владении: 0..=8 и 9+ (телеметрия 9 и 10+ сливаются).
const POSS_BINS: usize = 10;

/// Доли из счётчиков; пустая сумма даёт нули.
pub fn normalise(counts: &[f64]) -> Vec<f64> {
    let sum: f64 = counts.iter().sum();
    if sum <= 0.0 {
        return vec![0.0; counts.len()];
    }
    counts.iter().map(|x| x / sum).collect()
}

/// Статистика KS для двух наборов долей: максимум |F − G|.
pub fn ks(actual: &[f64], reference: &[f64]) -> f64 {
    let (mut ca, mut cr, mut out) = (0.0f64, 0.0f64, 0.0f64);
    for (&a, &r) in actual.iter().zip(reference) {
        ca += a;
        cr += r;
        out = out.max((ca - cr).abs());
    }
    out
}

/// Wasserstein-1 по индексу корзины (в корзинах): сумма |F − G|.
pub fn w1(actual: &[f64], reference: &[f64]) -> f64 {
    let (mut ca, mut cr, mut out) = (0.0f64, 0.0f64, 0.0f64);
    for (&a, &r) in actual.iter().zip(reference) {
        ca += a;
        cr += r;
        out += (ca - cr).abs();
    }
    out
}

/// Строки распределений в порядке целей.
pub(super) fn rows(recs: &[MatchRecord], targets: &Targets, tel: &Telemetry) -> Vec<DistRow> {
    targets
        .distributions
        .iter()
        .map(|t| row(t, recs, tel))
        .collect()
}

fn row(t: &DistTarget, recs: &[MatchRecord], tel: &Telemetry) -> DistRow {
    let counts = fit(actual_counts(&t.id, recs, tel), t.reference.len());
    let actual = normalise(&counts);
    let reference = normalise(&t.reference);
    let ks = ks(&actual, &reference);
    let w1 = w1(&actual, &reference);
    DistRow {
        id: t.id.clone(),
        label: t.label.clone(),
        bins: t.bins.clone(),
        actual,
        reference,
        ks,
        w1,
        max_ks: t.max_ks,
        status: if ks <= t.max_ks {
            Status::Ok
        } else {
            Status::High
        },
    }
}

/// Привести счётчики к числу корзин цели (переполнение — в последнюю).
fn fit(mut counts: Vec<f64>, n: usize) -> Vec<f64> {
    if counts.len() > n && n > 0 {
        let tail: f64 = counts[n - 1..].iter().sum();
        counts.truncate(n - 1);
        counts.push(tail);
    }
    counts.resize(n, 0.0);
    counts
}

fn actual_counts(id: &str, recs: &[MatchRecord], tel: &Telemetry) -> Vec<f64> {
    match id {
        "total_goals" => total_goals(recs),
        "goals_by_period" => goals_by_period(tel),
        "pass_length" => pass_length(tel),
        "shot_distance" => team_hist(&tel.shot_dist_hist),
        "shot_xg" => team_hist(&tel.shot_xg_hist),
        "possession_passes" => possession(tel),
        _ => Vec::new(),
    }
}

fn total_goals(recs: &[MatchRecord]) -> Vec<f64> {
    let mut out = vec![0.0; TOTAL_GOALS_BINS];
    for r in recs {
        let goals = (r.goals[0] + r.goals[1]) as usize;
        out[goals.min(TOTAL_GOALS_BINS - 1)] += 1.0;
    }
    out
}

fn goals_by_period(tel: &Telemetry) -> Vec<f64> {
    let mut out = vec![0.0; PERIOD_BINS];
    for buckets in &tel.goals_by_bucket {
        for (b, &v) in buckets.iter().enumerate().take(GOAL_BUCKET_COUNT) {
            out[b.min(PERIOD_BINS - 1)] += v as f64;
        }
    }
    out
}

fn pass_length(tel: &Telemetry) -> Vec<f64> {
    let hist = team_hist(&tel.pass_len_hist);
    let mut out = vec![0.0; PASS_GROUPS];
    for (b, &v) in hist.iter().enumerate().take(PASS_LEN_BINS) {
        let group = if b < PASS_EDGE_LOW {
            0
        } else if b < PASS_EDGE_MID {
            1
        } else {
            2
        };
        out[group] += v;
    }
    out
}

fn possession(tel: &Telemetry) -> Vec<f64> {
    let hist = team_hist(&tel.poss_passes_hist);
    let mut out = vec![0.0; POSS_BINS];
    for (b, &v) in hist.iter().enumerate().take(POSS_PASS_BINS) {
        out[b.min(POSS_BINS - 1)] += v;
    }
    out
}

fn team_hist<const N: usize>(hist: &[[u32; N]; 2]) -> Vec<f64> {
    let mut out = vec![0.0; N];
    for team in hist {
        for (i, &v) in team.iter().enumerate() {
            out[i] += v as f64;
        }
    }
    out
}
