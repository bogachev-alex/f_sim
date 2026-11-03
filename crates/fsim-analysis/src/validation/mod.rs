//! Сводная валидация пакета: агрегаты §1, распределения §2, диапазоны, физика, порядки и
//! патологии §9 (`REQ-M7-004`).

pub mod dist;
pub mod pathology;
pub mod physics;
pub mod ranges;

use crate::aggregate;
use crate::record::MatchRecord;
use crate::targets::{status, Status, Targets};
use fsim_core::telemetry::Telemetry;
use serde::Serialize;

/// Результат валидации; HTML-отчёт m7-005 только отображает его.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct Validation {
    pub aggregates: Vec<AggRow>,
    pub distributions: Vec<DistRow>,
    pub ranges: Vec<RangeRow>,
    pub physics: Vec<PositionRow>,
    pub orderings: Vec<OrderRow>,
    pub pathologies: Vec<PathRow>,
    pub deviations: Vec<String>,
}

/// Строка агрегата §1.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AggRow {
    pub id: String,
    pub label: String,
    pub lo: f64,
    pub hi: f64,
    pub value: Option<f64>,
    pub ci: Option<f64>,
    pub status: Option<Status>,
}

/// Строка распределения: факт, эталон, KS и W1 в корзинах.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct DistRow {
    pub id: String,
    pub label: String,
    pub bins: Vec<String>,
    pub actual: Vec<f64>,
    pub reference: Vec<f64>,
    pub ks: f64,
    pub w1: f64,
    pub max_ks: f64,
    pub status: Status,
}

/// Строка скалярного диапазона.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct RangeRow {
    pub id: String,
    pub label: String,
    pub lo: f64,
    pub hi: f64,
    pub value: Option<f64>,
    pub status: Option<Status>,
}

/// Средние физики по позиционной группе.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PositionRow {
    pub group: String,
    pub label: String,
    pub dist_km: f64,
    pub sprints: f64,
    pub max_speed_ms: f64,
}

/// Булев порядок.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct OrderRow {
    pub id: String,
    pub label: String,
    pub ok: bool,
}

/// Статус патологии: красный при превышении порога.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum PathStatus {
    Ok,
    Red,
}

impl PathStatus {
    pub fn label(self) -> &'static str {
        match self {
            PathStatus::Ok => "ok",
            PathStatus::Red => "red",
        }
    }
}

/// Строка порога патологии.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct PathRow {
    pub id: String,
    pub label: String,
    pub value: f64,
    pub max: f64,
    pub status: PathStatus,
}

/// Суммарная телеметрия пакета через [`Telemetry::merge`].
pub fn merged_telemetry(recs: &[MatchRecord]) -> Telemetry {
    let mut tel = Telemetry::new();
    for r in recs {
        tel.merge(&r.telemetry);
    }
    tel
}

/// Проверить пакет против целей. Детерминирован: порядок строк задаёт `targets`.
pub fn validate(recs: &[MatchRecord], targets: &Targets) -> Validation {
    let tel = merged_telemetry(recs);
    let aggregates = aggregate_rows(recs, targets);
    let distributions = dist::rows(recs, targets, &tel);
    let ranges = ranges::rows(recs, targets, &tel);
    let physics = physics::rows(recs, &tel);
    let orderings = physics::ordering_rows(recs, targets, &tel);
    let pathologies = pathology::rows(recs, targets, &tel);
    let deviations = deviations(
        &aggregates,
        &distributions,
        &ranges,
        &orderings,
        &pathologies,
    );
    Validation {
        aggregates,
        distributions,
        ranges,
        physics,
        orderings,
        pathologies,
        deviations,
    }
}

fn aggregate_rows(recs: &[MatchRecord], targets: &Targets) -> Vec<AggRow> {
    targets
        .aggregates
        .iter()
        .map(|t| {
            let est = aggregate::estimate(&t.id, recs);
            AggRow {
                id: t.id.clone(),
                label: t.label.clone(),
                lo: t.lo,
                hi: t.hi,
                value: est.map(|e| e.value),
                ci: est.map(|e| e.ci),
                status: est.map(|e| status(t.lo, t.hi, e.value)),
            }
        })
        .collect()
}

fn deviations(
    aggregates: &[AggRow],
    distributions: &[DistRow],
    ranges: &[RangeRow],
    orderings: &[OrderRow],
    pathologies: &[PathRow],
) -> Vec<String> {
    let mut out = Vec::new();
    for a in aggregates {
        if let (Some(v), Some(st)) = (a.value, a.status) {
            if st != Status::Ok {
                out.push(format!(
                    "агрегат {}: {v:.3} вне {:.2}–{:.2} ({})",
                    a.label,
                    a.lo,
                    a.hi,
                    st.label()
                ));
            }
        }
    }
    for d in distributions {
        if d.status != Status::Ok {
            out.push(format!(
                "распределение {}: KS {:.3} > {:.3}",
                d.label, d.ks, d.max_ks
            ));
        }
    }
    for r in ranges {
        if let (Some(v), Some(st)) = (r.value, r.status) {
            if st != Status::Ok {
                out.push(format!(
                    "диапазон {}: {v:.3} вне {:.2}–{:.2} ({})",
                    r.label,
                    r.lo,
                    r.hi,
                    st.label()
                ));
            }
        }
    }
    for o in orderings {
        if !o.ok {
            out.push(format!("порядок {}: не выполнено", o.label));
        }
    }
    for p in pathologies {
        if p.status == PathStatus::Red {
            out.push(format!(
                "патология {}: {:.3} > {:.3}",
                p.label, p.value, p.max
            ));
        }
    }
    out
}
