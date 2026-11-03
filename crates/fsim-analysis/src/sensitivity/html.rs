//! HTML-страница чувствительности в каркасе m7-005 (`REQ-M7-006`).

use super::effect::{ExpectStatus, Paired};
use super::run::FactorResult;
use crate::report::html::{badge, esc, f, page_end, section_start, shell};
use crate::report::svg::num;
use std::fmt::Write;
use std::path::Path;

/// Параметры прогона для шапки страницы.
#[derive(Clone, Debug)]
pub struct SensitivityMeta {
    pub n: usize,
    pub seed0: u64,
    pub threads: usize,
    pub elapsed_s: f64,
}

impl Default for SensitivityMeta {
    fn default() -> Self {
        SensitivityMeta {
            n: 0,
            seed0: 1,
            threads: 1,
            elapsed_s: 0.0,
        }
    }
}

fn status_class(s: ExpectStatus) -> &'static str {
    match s {
        ExpectStatus::Ok => "ok",
        ExpectStatus::TooSmall => "low",
        ExpectStatus::WrongSign | ExpectStatus::TooLarge => "high",
        ExpectStatus::Inconclusive | ExpectStatus::Info => "muted",
    }
}

fn status_badge(s: Option<ExpectStatus>) -> String {
    match s {
        Some(s) => badge(s.label(), status_class(s)),
        None => badge("—", "muted"),
    }
}

fn finite(x: f64) -> f64 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Полоса эффекта: нулевая линия, точка и усы 95% интервала.
fn effect_bar(p: &Paired) -> String {
    let (w, h, left, right) = (280.0, 34.0, 8.0, 8.0);
    let lo = finite(p.effect - p.ci).min(0.0);
    let hi = finite(p.effect + p.ci).max(0.0);
    let pad = ((hi - lo) * 0.15).max(0.01);
    let (dmin, dmax) = (lo - pad, hi + pad);
    let pw = w - left - right;
    let x = |v: f64| left + ((finite(v) - dmin) / (dmax - dmin)).clamp(0.0, 1.0) * pw;
    let mut out = String::with_capacity(420);
    let _ = write!(
        out,
        "<svg class=\"range\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"Эффект и 95% интервал\"><title>Эффект и 95% интервал</title>"
    );
    let _ = write!(
        out,
        "<line class=\"grid\" x1=\"{}\" y1=\"6\" x2=\"{}\" y2=\"28\"/>",
        num(x(0.0)),
        num(x(0.0))
    );
    let (c1, c2) = (x(p.effect - p.ci), x(p.effect + p.ci));
    let _ = write!(
        out,
        "<line class=\"act\" x1=\"{}\" y1=\"17\" x2=\"{}\" y2=\"17\"/><line class=\"act\" x1=\"{}\" y1=\"13\" x2=\"{}\" y2=\"21\"/><line class=\"act\" x1=\"{}\" y1=\"13\" x2=\"{}\" y2=\"21\"/>",
        num(c1),
        num(c2),
        num(c1),
        num(c2),
        num(c1),
        num(c2)
    );
    let _ = write!(
        out,
        "<circle class=\"act\" cx=\"{}\" cy=\"17\" r=\"3\"/></svg>",
        num(x(p.effect))
    );
    out
}

fn summary(out: &mut String, runs: &[FactorResult]) {
    section_start(out, "summary", "Сводка");
    let mut counts = [0usize; 6];
    for r in runs {
        for row in &r.rows {
            if let Some(s) = row.status {
                counts[s as usize] += 1;
            }
        }
    }
    let total: usize = counts.iter().sum();
    let _ = write!(
        out,
        "<ul><li>факторов: <strong>{}</strong></li><li>проверок: <strong>{total}</strong></li><li>ok: {}</li><li>не тот знак: {}</li><li>мало: {}</li><li>много: {}</li><li>неясно: {}</li><li>инфо: {}</li></ul></section>",
        runs.len(),
        counts[ExpectStatus::Ok as usize],
        counts[ExpectStatus::WrongSign as usize],
        counts[ExpectStatus::TooSmall as usize],
        counts[ExpectStatus::TooLarge as usize],
        counts[ExpectStatus::Inconclusive as usize],
        counts[ExpectStatus::Info as usize],
    );
}

fn table(out: &mut String, runs: &[FactorResult]) {
    section_start(out, "factors", "Факторы");
    out.push_str("<div class=\"tw\"><table><thead><tr><th>фактор</th><th>плечи</th><th>метрика</th><th>низ</th><th>верх</th><th>эффект ± CI</th><th>ожидание</th><th>статус</th><th>шкала</th></tr></thead><tbody>");
    for r in runs {
        for row in &r.rows {
            let p = &row.paired;
            let _ = write!(
                out,
                "<tr><td><code>{}</code></td><td>{} → {}</td><td><code>{}</code></td>",
                esc(&r.factor.id()),
                f(r.low, 2),
                f(r.high, 2),
                esc(row.metric.id())
            );
            let _ = write!(
                out,
                "<td>{}</td><td>{}</td><td>{} ± {}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                f(p.low_mean, 4),
                f(p.high_mean, 4),
                f(p.effect, 4),
                f(p.ci, 4),
                esc(row.expected.as_deref().unwrap_or("—")),
                status_badge(row.status),
                effect_bar(p)
            );
        }
    }
    out.push_str("</tbody></table></div></section>");
}

fn run_info(out: &mut String, meta: &SensitivityMeta) {
    section_start(out, "run-info", "Параметры прогона");
    let _ = write!(
        out,
        "<p class=\"meta\">матчей на плечо: {} · seed0: {} · потоков: {} · время: {} с</p></section>",
        meta.n,
        meta.seed0,
        meta.threads,
        f(meta.elapsed_s, 2)
    );
}

/// Детерминированная страница: тот же вход даёт тот же HTML.
pub fn render(runs: &[FactorResult], meta: &SensitivityMeta) -> String {
    let mut out = String::with_capacity(16 * 1024 + runs.len() * 1024);
    shell(&mut out, "Чувствительность", "docs/07-validation.md §8");
    summary(&mut out, runs);
    table(&mut out, runs);
    run_info(&mut out, meta);
    page_end(&mut out);
    out
}

/// Записать страницу, создав каталоги.
pub fn write_report(
    path: &Path,
    runs: &[FactorResult],
    meta: &SensitivityMeta,
) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("каталог отчёта {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, render(runs, meta)).map_err(|e| format!("отчёт {}: {e}", path.display()))
}
