//! Текстовая таблица `fsim sensitivity` (`REQ-M7-006`).

use super::run::FactorResult;
use super::Metric;

fn status(r: &super::run::FactorRow) -> &'static str {
    r.status.map_or("—", |s| s.label())
}

/// Полная таблица одного фактора: все метрики.
pub fn print_factor(r: &FactorResult) {
    println!(
        "фактор: {} · плечи {:.2} → {:.2}",
        r.factor.id(),
        r.low,
        r.high
    );
    println!(
        "{:<18} {:>10} {:>10} {:>18} {:>14} {:>10}",
        "метрика", "низ", "верх", "эффект ± CI", "ожидание", "статус"
    );
    for row in &r.rows {
        let p = &row.paired;
        println!(
            "{:<18} {:>10.4} {:>10.4} {:>10.4} ± {:<7.4} {:>14} {:>10}",
            row.metric.id(),
            p.low_mean,
            p.high_mean,
            p.effect,
            p.ci,
            row.expected.as_deref().unwrap_or("—"),
            status(row)
        );
    }
}

/// Компактная сводка `--all`: одна строка на фактор, эффект разницы голов.
pub fn print_summary(runs: &[FactorResult]) {
    println!("{:<24} {:>20} {:>10}", "фактор", "эффект ± CI", "статус");
    for r in runs {
        let Some(row) = r.row(Metric::GoalDiff) else {
            continue;
        };
        let st = r.worst().map_or("—", |s| s.label());
        println!(
            "{:<24} {:>10.4} ± {:<7.4} {:>10}",
            r.factor.id(),
            row.paired.effect,
            row.paired.ci,
            st
        );
    }
}
