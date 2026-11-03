//! Проверки `config/targets.json` при разборе (`REQ-M7-004`).

use super::Targets;

/// Допуск суммы эталонных долей.
const SUM_TOL: f64 = 1e-6;

pub(super) fn validate(t: &Targets) -> Result<(), String> {
    if t.aggregates.is_empty() {
        return Err("targets.json: пустой список агрегатов".into());
    }
    for (i, a) in t.aggregates.iter().enumerate() {
        if a.id.is_empty() {
            return Err(format!("targets.json: пустой id в агрегате {i}"));
        }
        if !ordered(a.lo, a.hi) {
            return Err(format!(
                "targets.json: `{}`: lo = {}, hi = {}, нужно lo < hi",
                a.id, a.lo, a.hi
            ));
        }
        if t.aggregates[..i].iter().any(|b| b.id == a.id) {
            return Err(format!("targets.json: повтор id `{}`", a.id));
        }
    }
    check_distributions(t)?;
    for (i, r) in t.ranges.iter().enumerate() {
        if r.id.is_empty() {
            return Err(format!("targets.json: пустой id в диапазоне {i}"));
        }
        if !ordered(r.lo, r.hi) {
            return Err(format!(
                "targets.json: `{}`: lo = {}, hi = {}, нужно lo < hi",
                r.id, r.lo, r.hi
            ));
        }
        if t.ranges[..i].iter().any(|b| b.id == r.id) {
            return Err(format!("targets.json: повтор диапазона `{}`", r.id));
        }
    }
    for (i, o) in t.orderings.iter().enumerate() {
        if o.id.is_empty() {
            return Err(format!("targets.json: пустой id в порядке {i}"));
        }
        if t.orderings[..i].iter().any(|b| b.id == o.id) {
            return Err(format!("targets.json: повтор порядка `{}`", o.id));
        }
    }
    for (i, p) in t.pathologies.iter().enumerate() {
        if p.id.is_empty() {
            return Err(format!("targets.json: пустой id в патологии {i}"));
        }
        if !p.max.is_finite() || p.max <= 0.0 {
            return Err(format!("targets.json: `{}`: max = {}", p.id, p.max));
        }
        if t.pathologies[..i].iter().any(|b| b.id == p.id) {
            return Err(format!("targets.json: повтор патологии `{}`", p.id));
        }
    }
    Ok(())
}

fn check_distributions(t: &Targets) -> Result<(), String> {
    for (i, d) in t.distributions.iter().enumerate() {
        if d.id.is_empty() {
            return Err(format!("targets.json: пустой id в распределении {i}"));
        }
        if d.bins.is_empty() || d.bins.len() != d.reference.len() {
            return Err(format!(
                "targets.json: `{}`: bins = {}, reference = {}",
                d.id,
                d.bins.len(),
                d.reference.len()
            ));
        }
        if !d.max_ks.is_finite() || d.max_ks <= 0.0 {
            return Err(format!("targets.json: `{}`: max_ks = {}", d.id, d.max_ks));
        }
        let mut sum = 0.0;
        for &share in &d.reference {
            if !share.is_finite() || !(0.0..=1.0).contains(&share) {
                return Err(format!("targets.json: `{}`: доля {share} вне 0..=1", d.id));
            }
            sum += share;
        }
        if (sum - 1.0).abs() > SUM_TOL {
            return Err(format!(
                "targets.json: `{}`: сумма эталона {sum}, нужно 1 ± {SUM_TOL}",
                d.id
            ));
        }
        if t.distributions[..i].iter().any(|b| b.id == d.id) {
            return Err(format!("targets.json: повтор распределения `{}`", d.id));
        }
    }
    Ok(())
}

fn ordered(lo: f64, hi: f64) -> bool {
    lo < hi && lo.is_finite() && hi.is_finite()
}
