//! HTML-страница отчёта: каркас, стили и общие помощники (`REQ-M7-005`).

use super::sections;
use crate::report::ReportMeta;
use crate::targets::Status;
use crate::validation::{PathStatus, Validation};
use std::fmt::Write;

/// Экранирование текста для HTML.
pub fn esc(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&#39;"),
            _ => out.push(c),
        }
    }
    out
}

/// Число с фиксированной точностью; нечисло — прочерк.
pub(crate) fn f(x: f64, p: usize) -> String {
    if x.is_finite() {
        format!("{x:.p$}", p = p)
    } else {
        "—".to_string()
    }
}

fn status_class(s: Status) -> &'static str {
    match s {
        Status::Ok => "ok",
        Status::Low => "low",
        Status::High => "high",
    }
}

pub(crate) fn badge(text: &str, class: &str) -> String {
    format!("<span class=\"badge {class}\">{}</span>", esc(text))
}

pub(crate) fn status_badge(st: Option<Status>) -> String {
    match st {
        Some(s) => badge(s.label(), status_class(s)),
        None => badge("н/д", "muted"),
    }
}

/// Начало самодостаточной страницы: шапка, стили и заголовок.
pub(crate) fn shell(out: &mut String, title: &str, subtitle: &str) {
    out.push_str("<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    let _ = write!(
        out,
        "<title>{}</title><style>{CSS}</style></head><body><main>",
        esc(title)
    );
    let _ = write!(
        out,
        "<h1>{}</h1><p class=\"sub\">{}</p>",
        esc(title),
        esc(subtitle)
    );
}

/// Закрыть страницу, начатую [`shell`].
pub(crate) fn page_end(out: &mut String) {
    out.push_str("</main></body></html>");
}

/// Полная самодостаточная страница.
pub fn page(meta: &ReportMeta, v: &Validation) -> String {
    let mut out = String::with_capacity(32 * 1024);
    head(&mut out, meta);
    summary(&mut out, v);
    sections::aggregates(&mut out, v);
    sections::distributions(&mut out, v);
    sections::ranges(&mut out, v);
    sections::physics(&mut out, v);
    sections::orderings(&mut out, v);
    sections::pathologies(&mut out, v);
    deviations(&mut out, v);
    run_info(&mut out, meta);
    out.push_str("</main></body></html>");
    out
}

fn head(out: &mut String, meta: &ReportMeta) {
    out.push_str("<!doctype html><html lang=\"ru\"><head><meta charset=\"utf-8\"><meta name=\"viewport\" content=\"width=device-width,initial-scale=1\">");
    let _ = write!(
        out,
        "<title>{}</title><style>{CSS}</style></head><body><main>",
        esc(&meta.title)
    );
    let _ = write!(
        out,
        "<h1>{}</h1><p class=\"sub\">Валидация пакета матчей</p>",
        esc(&meta.title)
    );
}

pub(crate) fn section_start(out: &mut String, id: &str, title: &str) {
    let _ = write!(out, "<section id=\"{id}\"><h2>{}</h2>", esc(title));
}

fn pass_count<T>(rows: &[T], ok: impl Fn(&T) -> bool) -> (usize, usize) {
    (rows.iter().filter(|r| ok(r)).count(), rows.len())
}

fn summary(out: &mut String, v: &Validation) {
    section_start(out, "summary", "Сводка");
    let red = v
        .pathologies
        .iter()
        .filter(|p| p.status == PathStatus::Red)
        .count();
    let aggs = pass_count(&v.aggregates, |r| r.status == Some(Status::Ok));
    let dists = pass_count(&v.distributions, |r| r.status == Status::Ok);
    let ranges = pass_count(&v.ranges, |r| r.status == Some(Status::Ok));
    let orders = pass_count(&v.orderings, |r| r.ok);
    let path = pass_count(&v.pathologies, |r| r.status != PathStatus::Red);
    let _ = write!(out, "<ul><li>отклонений: <strong>{}</strong></li><li>красных патологий: <strong>{red}</strong></li>", v.deviations.len());
    let _ = write!(out, "<li>агрегаты: {}/{} ok</li><li>распределения: {}/{} ok</li><li>диапазоны: {}/{} ok</li><li>порядки: {}/{} ok</li><li>патологии: {}/{} не красные</li></ul></section>",
        aggs.0, aggs.1, dists.0, dists.1, ranges.0, ranges.1, orders.0, orders.1, path.0, path.1);
}

fn deviations(out: &mut String, v: &Validation) {
    section_start(out, "deviations", "Отклонения");
    if v.deviations.is_empty() {
        out.push_str("<p class=\"meta\">отклонений нет</p>");
    } else {
        out.push_str("<ul class=\"dev\">");
        for d in &v.deviations {
            let _ = write!(out, "<li>{}</li>", esc(d));
        }
        out.push_str("</ul>");
    }
    out.push_str("</section>");
}

fn run_info(out: &mut String, m: &ReportMeta) {
    section_start(out, "run-info", "Параметры прогона");
    let coach = if m.coach {
        "включён"
    } else {
        "выключен"
    };
    let _ = write!(out, "<p class=\"meta\">матчей: {} · seed0: {} · {} против {} · схемы {} / {} · дом: {} · тренер: {coach} · потоков: {} · время: {} с</p></section>",
        m.n, m.seed0, esc(&m.style_a), esc(&m.style_b), esc(&m.formation_a), esc(&m.formation_b), esc(&m.home), m.threads, f(m.elapsed_s, 2));
}

const CSS: &str = r#":root{--bg:#fff;--fg:#1d2330;--muted:#667085;--line:#d0d5dd;--card:#f7f8fa;--ok:#1a7f37;--low:#b54708;--high:#b42318;--red:#b42318;--ref:#98a2b3;--act:#2f6fed}
@media (prefers-color-scheme:dark){:root{--bg:#0f1115;--fg:#e6e8ee;--muted:#98a2b3;--line:#2a2f3a;--card:#171b22;--ok:#4ade80;--low:#fbbf24;--high:#f87171;--red:#f87171;--ref:#64748b;--act:#60a5fa}}
*{box-sizing:border-box}body{margin:0;padding:16px;background:var(--bg);color:var(--fg);font:14px/1.45 system-ui,-apple-system,"Segoe UI",sans-serif}
main{max-width:960px;margin:0 auto}h1{font-size:1.35rem}h2{font-size:1.15rem;margin-top:2rem;border-bottom:1px solid var(--line);padding-bottom:.25rem}
h3{font-size:1rem;margin:1rem 0 .4rem}code{font-size:.9em}.sub,.meta{color:var(--muted)}
.tw{overflow-x:auto}table{border-collapse:collapse;width:100%;min-width:520px;margin:.5rem 0}
th,td{text-align:left;padding:.35rem .5rem;border-bottom:1px solid var(--line);vertical-align:middle}
th{font-weight:600;color:var(--muted)}tr.red td{background:color-mix(in srgb,var(--red) 14%,transparent)}
.badge{display:inline-block;padding:.1rem .45rem;border-radius:999px;font-weight:600;border:1px solid currentColor}
.badge.ok{color:var(--ok)}.badge.low{color:var(--low)}.badge.high,.badge.red{color:var(--high)}.badge.muted{color:var(--muted)}
svg{display:block;max-width:100%;height:auto;margin:.4rem 0}svg .frame{fill:var(--card)}svg .grid{stroke:var(--line);stroke-width:1}
svg .lbl{fill:var(--muted);font-size:10px}svg .ref{fill:var(--ref)}svg .act{fill:var(--act)}
svg line.act{stroke:var(--act);stroke-width:2}svg circle.act{fill:var(--act)}ul.dev{padding-left:1.2rem}
@media(max-width:560px){body{padding:10px}table{min-width:0}}"#;
