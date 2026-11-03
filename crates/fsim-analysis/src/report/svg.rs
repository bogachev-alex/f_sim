//! Небольшие inline-SVG графики отчёта (`REQ-M7-005`): без внешних ресурсов и скриптов.

use super::html::esc;
use std::fmt::Write;

/// Конечное число; NaN и бесконечность заменяются нулём.
fn finite(x: f64) -> f64 {
    if x.is_finite() {
        x
    } else {
        0.0
    }
}

/// Координата с одним знаком после запятой.
pub(crate) fn num(x: f64) -> String {
    format!("{:.1}", finite(x))
}

/// Максимум набора с защитой от пустоты и нулей.
fn safe_max(values: &[f64]) -> f64 {
    let m = values
        .iter()
        .copied()
        .filter(|v| v.is_finite())
        .fold(0.0f64, f64::max);
    if m > 0.0 {
        m
    } else {
        1.0
    }
}

/// Пара сгруппированных столбцов «факт / эталон» с осью и легендой.
pub fn bar_pairs(labels: &[String], actual: &[f64], reference: &[f64], w: f64, h: f64) -> String {
    let n = labels.len();
    let max = safe_max(&[actual.to_vec(), reference.to_vec()].concat());
    let (left, right, top, bottom) = (48.0, 12.0, 30.0, 22.0);
    let pw = (finite(w) - left - right).max(20.0);
    let ph = (finite(h) - top - bottom).max(20.0);
    let group = if n == 0 { pw } else { pw / n as f64 };
    let bw = (group * 0.32).max(1.0);
    let y = move |v: f64| top + ph - (finite(v) / max).clamp(0.0, 1.0) * ph;
    let mut out = String::with_capacity(512 + n * 160);
    let _ = write!(
        out,
        "<svg class=\"chart\" viewBox=\"0 0 {} {}\" role=\"img\" aria-label=\"Сравнение факта и эталона\"><title>Сравнение факта и эталона</title>",
        finite(w),
        finite(h)
    );
    out.push_str("<rect class=\"frame\" x=\"0\" y=\"0\" width=\"100%\" height=\"100%\"/>");
    legend(&mut out, left, 12.0);
    axis(&mut out, left, pw, max, &y);
    for (i, label) in labels.iter().enumerate() {
        let x0 = left + group * i as f64 + (group - 2.0 * bw) / 2.0;
        let a = actual.get(i).copied().unwrap_or(0.0);
        let r = reference.get(i).copied().unwrap_or(0.0);
        bar(&mut out, x0, y(a), bw, y(0.0) - y(a), "act");
        bar(&mut out, x0 + bw, y(r), bw, y(0.0) - y(r), "ref");
        let _ = write!(
            out,
            "<text class=\"lbl\" x=\"{}\" y=\"{}\" text-anchor=\"middle\">{}</text>",
            num(x0 + bw),
            num(finite(h) - 6.0),
            esc(label)
        );
    }
    out.push_str("</svg>");
    out
}

fn axis(out: &mut String, left: f64, pw: f64, max: f64, y: &impl Fn(f64) -> f64) {
    for tick in 0..=2 {
        let v = max * tick as f64 / 2.0;
        let ty = y(v);
        let _ = write!(
            out,
            "<line class=\"grid\" x1=\"{}\" y1=\"{}\" x2=\"{}\" y2=\"{}\"/><text class=\"lbl\" x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text>",
            num(left),
            num(ty),
            num(left + pw),
            num(ty),
            num(left - 4.0),
            num(ty + 3.0),
            num(v)
        );
    }
}

fn bar(out: &mut String, x: f64, y: f64, w: f64, h: f64, class: &str) {
    let _ = write!(
        out,
        "<rect class=\"{class}\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"{}\"/>",
        num(x),
        num(y),
        num(w),
        num(h.max(0.0))
    );
}

fn legend(out: &mut String, x: f64, y: f64) {
    out.push_str("<rect class=\"ref\" x=\"");
    let _ = write!(out, "{}", num(x));
    out.push_str("\" y=\"");
    let _ = write!(out, "{}", num(y - 9.0));
    out.push_str("\" width=\"10\" height=\"9\"/><text class=\"lbl\" x=\"");
    let _ = write!(out, "{}", num(x + 14.0));
    out.push_str("\" y=\"");
    let _ = write!(out, "{}", num(y));
    out.push_str("\">эталон</text>");
    out.push_str("<rect class=\"act\" x=\"");
    let _ = write!(out, "{}", num(x + 72.0));
    out.push_str("\" y=\"");
    let _ = write!(out, "{}", num(y - 9.0));
    out.push_str("\" width=\"10\" height=\"9\"/><text class=\"lbl\" x=\"");
    let _ = write!(out, "{}", num(x + 86.0));
    out.push_str("\" y=\"");
    let _ = write!(out, "{}", num(y));
    out.push_str("\">факт</text>");
}

/// Горизонтальная полоса: целевой коридор, точечная оценка и усы доверительного интервала.
pub fn range_bar(value: Option<f64>, lo: f64, hi: f64, ci: Option<f64>) -> String {
    let (w, h) = (280.0, 34.0);
    let (left, right) = (8.0, 8.0);
    let pw = w - left - right;
    let (mut dmin, mut dmax) = (finite(lo).min(finite(hi)), finite(lo).max(finite(hi)));
    let span = (dmax - dmin).abs();
    let pad = if span > 0.0 { span * 0.15 } else { 1.0 };
    dmin -= pad;
    dmax += pad;
    let x = |v: f64| left + ((finite(v) - dmin) / (dmax - dmin)).clamp(0.0, 1.0) * pw;
    let (x1, x2) = (x(lo), x(hi));
    let mut out = String::with_capacity(480);
    let _ = write!(
        out,
        "<svg class=\"range\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"Целевой коридор и оценка\"><title>Целевой коридор и оценка</title>"
    );
    let _ = write!(
        out,
        "<rect class=\"ref\" x=\"{}\" y=\"11\" width=\"{}\" height=\"12\" rx=\"2\"/>",
        num(x1.min(x2)),
        num((x1 - x2).abs().max(1.0))
    );
    if let (Some(v), Some(c)) = (value, ci) {
        let c = finite(c).abs();
        whisker(&mut out, x(v - c), x(v + c));
    }
    if let Some(v) = value {
        marker(&mut out, x(v));
    }
    out.push_str("</svg>");
    out
}

fn whisker(out: &mut String, x1: f64, x2: f64) {
    let _ = write!(
        out,
        "<line class=\"act\" x1=\"{}\" y1=\"17\" x2=\"{}\" y2=\"17\"/><line class=\"act\" x1=\"{}\" y1=\"13\" x2=\"{}\" y2=\"21\"/><line class=\"act\" x1=\"{}\" y1=\"13\" x2=\"{}\" y2=\"21\"/>",
        num(x1),
        num(x2),
        num(x1),
        num(x2),
        num(x1),
        num(x2)
    );
}

fn marker(out: &mut String, x: f64) {
    let _ = write!(
        out,
        "<line class=\"act\" x1=\"{}\" y1=\"7\" x2=\"{}\" y2=\"27\"/><circle class=\"act\" cx=\"{}\" cy=\"17\" r=\"3\"/>",
        num(x),
        num(x),
        num(x)
    );
}

/// Горизонтальные столбцы по позиционным группам.
pub fn hbar(values: &[f64], labels: &[String]) -> String {
    let n = values.len();
    let max = safe_max(values);
    let (w, left, right, row, top) = (420.0, 118.0, 34.0, 22.0, 8.0);
    let pw = w - left - right;
    let h = top + row * n as f64 + 8.0;
    let mut out = String::with_capacity(256 + n * 160);
    let _ = write!(
        out,
        "<svg class=\"hbar\" viewBox=\"0 0 {w} {h}\" role=\"img\" aria-label=\"Распределение по позициям\"><title>Распределение по позициям</title>"
    );
    for i in 0..n {
        let y = top + row * i as f64 + 4.0;
        let v = values.get(i).copied().unwrap_or(0.0);
        let bw = (finite(v) / max).clamp(0.0, 1.0) * pw;
        let _ = write!(
            out,
            "<text class=\"lbl\" x=\"{}\" y=\"{}\" text-anchor=\"end\">{}</text><rect class=\"act\" x=\"{}\" y=\"{}\" width=\"{}\" height=\"14\" rx=\"2\"/><text class=\"lbl\" x=\"{}\" y=\"{}\">{}</text>",
            num(left - 6.0),
            num(y + 11.0),
            esc(labels.get(i).map_or("", String::as_str)),
            num(left),
            num(y),
            num(bw),
            num(left + bw + 4.0),
            num(y + 11.0),
            num(v)
        );
    }
    out.push_str("</svg>");
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_and_outlier_do_not_produce_nan() {
        let labels = vec!["a".to_string(), "b".to_string()];
        let zero = bar_pairs(&labels, &[0.0, 0.0], &[0.0, 0.0], 400.0, 180.0);
        assert!(!zero.contains("NaN") && !zero.contains("inf"));
        let outlier = bar_pairs(&labels, &[1.0, 1.0e12], &[0.0, 2.0], 400.0, 180.0);
        assert!(!outlier.contains("NaN") && !outlier.contains("inf"));
    }

    #[test]
    fn range_bar_clamps_outside_values() {
        let inside = range_bar(Some(100.0), 1.0, 2.0, Some(5.0));
        assert!(!inside.contains("NaN") && !inside.contains("inf"));
        assert!(!inside.contains("x1=\"-") && !inside.contains("cx=\"-"));
        let low = range_bar(Some(-100.0), 1.0, 2.0, None);
        assert!(!low.contains("NaN") && !low.contains("cx=\"-"));
    }
}
