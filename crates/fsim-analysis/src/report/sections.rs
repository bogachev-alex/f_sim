//! Разделы отчёта с таблицами и графиками (`REQ-M7-005`).

use super::html::{badge, esc, f, section_start, status_badge};
use super::svg;
use crate::validation::{PathRow, PathStatus, Validation};
use std::fmt::Write;

pub(super) fn aggregates(out: &mut String, v: &Validation) {
    section_start(out, "aggregates", "Агрегаты");
    if v.aggregates.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    } else {
        out.push_str("<div class=\"tw\"><table><thead><tr><th>id</th><th>метрика</th><th>цель</th><th>факт</th><th>95% CI</th><th>статус</th><th>шкала</th></tr></thead><tbody>");
        for a in &v.aggregates {
            agg_row(out, a);
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("</section>");
}

fn agg_row(out: &mut String, a: &crate::validation::AggRow) {
    let _ = write!(
        out,
        "<tr><td><code>{}</code></td><td>{}</td><td>{}–{}</td>",
        esc(&a.id),
        esc(&a.label),
        f(a.lo, 2),
        f(a.hi, 2)
    );
    match (a.value, a.ci) {
        (Some(value), Some(ci)) => {
            let _ = write!(
                out,
                "<td>{}</td><td>±{}</td><td>{}</td>",
                f(value, 3),
                f(ci, 3),
                status_badge(a.status)
            );
        }
        _ => {
            let _ = write!(out, "<td>—</td><td>—</td><td>{}</td>", status_badge(None));
        }
    }
    let _ = write!(
        out,
        "<td>{}</td></tr>",
        svg::range_bar(a.value, a.lo, a.hi, a.ci)
    );
}

pub(super) fn distributions(out: &mut String, v: &Validation) {
    section_start(out, "distributions", "Распределения");
    if v.distributions.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    }
    for d in &v.distributions {
        let _ = write!(
            out,
            "<h3><code>{}</code> {}</h3><div class=\"chart\">",
            esc(&d.id),
            esc(&d.label)
        );
        out.push_str(&svg::bar_pairs(
            &d.bins,
            &d.actual,
            &d.reference,
            520.0,
            190.0,
        ));
        let _ = write!(
            out,
            "</div><p class=\"meta\">KS {} · W1 {} · порог KS {} · статус {}</p>",
            f(d.ks, 3),
            f(d.w1, 3),
            f(d.max_ks, 3),
            status_badge(Some(d.status))
        );
    }
    out.push_str("</section>");
}

pub(super) fn ranges(out: &mut String, v: &Validation) {
    section_start(out, "ranges", "Диапазоны");
    if v.ranges.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    } else {
        out.push_str("<div class=\"tw\"><table><thead><tr><th>id</th><th>метрика</th><th>цель</th><th>факт</th><th>статус</th><th>шкала</th></tr></thead><tbody>");
        for r in &v.ranges {
            let fact = r.value.map_or("—".to_string(), |x| f(x, 3));
            let _ = write!(out, "<tr><td><code>{}</code></td><td>{}</td><td>{}–{}</td><td>{fact}</td><td>{}</td><td>{}</td></tr>",
                esc(&r.id), esc(&r.label), f(r.lo, 2), f(r.hi, 2), status_badge(r.status), svg::range_bar(r.value, r.lo, r.hi, None));
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("</section>");
}

pub(super) fn physics(out: &mut String, v: &Validation) {
    section_start(out, "physics", "Физика по позициям");
    if v.physics.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    } else {
        out.push_str("<div class=\"tw\"><table><thead><tr><th>группа</th><th>позиция</th><th>дистанция, км</th><th>спринты</th><th>макс., м/с</th></tr></thead><tbody>");
        for p in &v.physics {
            let _ = write!(
                out,
                "<tr><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&p.group),
                esc(&p.label),
                f(p.dist_km, 2),
                f(p.sprints, 1),
                f(p.max_speed_ms, 2)
            );
        }
        out.push_str("</tbody></table></div>");
        let values: Vec<f64> = v.physics.iter().map(|p| p.dist_km).collect();
        let labels: Vec<String> = v.physics.iter().map(|p| p.group.clone()).collect();
        out.push_str(&svg::hbar(&values, &labels));
    }
    out.push_str("</section>");
}

pub(super) fn orderings(out: &mut String, v: &Validation) {
    section_start(out, "orderings", "Порядки");
    if v.orderings.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    } else {
        out.push_str("<div class=\"tw\"><table><thead><tr><th>id</th><th>проверка</th><th>статус</th></tr></thead><tbody>");
        for o in &v.orderings {
            let st = if o.ok {
                badge("ok", "ok")
            } else {
                badge("не выполнено", "red")
            };
            let _ = write!(
                out,
                "<tr><td><code>{}</code></td><td>{}</td><td>{st}</td></tr>",
                esc(&o.id),
                esc(&o.label)
            );
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("</section>");
}

fn path_badge(p: &PathRow) -> String {
    match p.status {
        PathStatus::Red => badge("red", "red"),
        PathStatus::Ok => badge("ok", "ok"),
    }
}

pub(super) fn pathologies(out: &mut String, v: &Validation) {
    section_start(out, "pathologies", "Патологии");
    if v.pathologies.is_empty() {
        out.push_str("<p class=\"meta\">нет данных</p>");
    } else {
        out.push_str("<div class=\"tw\"><table><thead><tr><th>id</th><th>патология</th><th>факт</th><th>порог</th><th>статус</th></tr></thead><tbody>");
        for p in &v.pathologies {
            let class = if p.status == PathStatus::Red {
                " class=\"red\""
            } else {
                ""
            };
            let _ = write!(out, "<tr{class}><td><code>{}</code></td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
                esc(&p.id), esc(&p.label), f(p.value, 3), f(p.max, 3), path_badge(p));
        }
        out.push_str("</tbody></table></div>");
    }
    out.push_str("</section>");
}
