//! HTML-отчёт валидации (`REQ-M7-005`).

use fsim_analysis::report::{html::esc, render_html, svg, write_report, ReportMeta};
use fsim_analysis::runner::{run_batch, BatchSpec};
use fsim_analysis::targets::{Status, Targets};
use fsim_analysis::validation::{
    AggRow, DistRow, OrderRow, PathRow, PathStatus, PositionRow, RangeRow, Validation,
};
use fsim_core::config::Config;
use fsim_gen::GenConfig;
use std::path::{Path, PathBuf};

fn agg(id: &str, status: Status) -> AggRow {
    AggRow {
        id: id.into(),
        label: format!("агрегат {id}"),
        lo: 1.0,
        hi: 2.0,
        value: Some(3.0),
        ci: Some(0.2),
        status: Some(status),
    }
}

fn crafted() -> Validation {
    Validation {
        aggregates: vec![agg("agg_ok", Status::Ok), agg("agg_fail", Status::High)],
        distributions: vec![DistRow {
            id: "dist_fail".into(),
            label: "распределение dist_fail".into(),
            bins: vec!["0".into(), "1".into(), "2+".into()],
            actual: vec![0.2, 0.5, 0.3],
            reference: vec![0.3, 0.4, 0.3],
            ks: 0.2,
            w1: 0.2,
            max_ks: 0.1,
            status: Status::High,
        }],
        ranges: vec![RangeRow {
            id: "range_fail".into(),
            label: "диапазон range_fail".into(),
            lo: 1.0,
            hi: 2.0,
            value: Some(9.0),
            status: Some(Status::High),
        }],
        physics: vec![PositionRow {
            group: "CB".into(),
            label: "центральные защитники".into(),
            dist_km: 10.5,
            sprints: 20.0,
            max_speed_ms: 7.5,
        }],
        orderings: vec![OrderRow {
            id: "order_fail".into(),
            label: "порядок order_fail".into(),
            ok: false,
        }],
        pathologies: vec![
            PathRow {
                id: "path_ok".into(),
                label: "патология path_ok".into(),
                value: 0.1,
                max: 0.2,
                status: PathStatus::Ok,
            },
            PathRow {
                id: "path_fail".into(),
                label: "патология path_fail".into(),
                value: 0.9,
                max: 0.2,
                status: PathStatus::Red,
            },
        ],
        deviations: vec!["агрегат agg_fail вне цели".into()],
    }
}

fn meta() -> ReportMeta {
    ReportMeta {
        title: "Отчёт <тест> & проверка".into(),
        n: 8,
        seed0: 7,
        style_a: "positional".into(),
        style_b: "gegenpress".into(),
        formation_a: "4-3-3".into(),
        formation_b: "4-4-2".into(),
        home: "по очереди".into(),
        coach: true,
        threads: 2,
        elapsed_s: 1.25,
    }
}

fn temp_dir(tag: &str) -> PathBuf {
    let p = std::env::temp_dir().join(format!("fsim-report-{tag}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&p);
    p
}

#[test]
fn esc_covers_html_specials_and_labels_are_escaped() {
    assert_eq!(esc("&<>\"'"), "&amp;&lt;&gt;&quot;&#39;");
    let mut v = crafted();
    v.aggregates[0].label = "<script>alert(1)</script>".into();
    let page = render_html(&meta(), &v);
    assert!(!page.contains("<script"));
    assert!(page.contains("&lt;script&gt;alert(1)&lt;/script&gt;"));
}

#[test]
fn crafted_report_has_all_rows_statuses_and_headings() {
    let v = crafted();
    let page = render_html(&meta(), &v);
    for id in [
        "agg_ok",
        "agg_fail",
        "dist_fail",
        "range_fail",
        "order_fail",
        "path_ok",
        "path_fail",
    ] {
        assert!(page.contains(id), "нет id {id}");
    }
    for label in [
        "агрегат agg_fail",
        "распределение dist_fail",
        "диапазон range_fail",
        "порядок order_fail",
        "патология path_fail",
        "центральные защитники",
        "агрегат agg_fail вне цели",
    ] {
        assert!(page.contains(label), "нет метки {label}");
    }
    for word in ["ok", "высоко", "не выполнено", "red"] {
        assert!(page.contains(word), "нет статуса {word}");
    }
    assert!(page.contains("class=\"red\""));
    for heading in [
        "Сводка",
        "Агрегаты",
        "Распределения",
        "Диапазоны",
        "Физика по позициям",
        "Порядки",
        "Патологии",
        "Отклонения",
        "Параметры прогона",
    ] {
        assert!(page.contains(heading), "нет раздела {heading}");
    }
}

#[test]
fn structure_is_self_contained() {
    let mut v = crafted();
    for i in 0..100 {
        v.aggregates
            .push(agg(&format!("agg_extra_{i}"), Status::Ok));
    }
    let page = render_html(&meta(), &v);
    assert_eq!(page.matches("<svg").count(), page.matches("</svg>").count());
    assert!(!page.contains("<script"));
    assert!(!page.contains("http://") && !page.contains("https://"));
    assert!(!page.contains("src=") && !page.contains("href="));
    assert!(page.len() < 500 * 1024, "страница {} байт", page.len());
}

#[test]
fn render_is_deterministic_and_reflects_changes() {
    let v = crafted();
    let a = render_html(&meta(), &v);
    let b = render_html(&meta(), &v);
    assert_eq!(a, b);
    let mut changed = v.clone();
    changed.aggregates[0].value = Some(1.5);
    assert_ne!(a, render_html(&meta(), &changed));
}

#[test]
fn svg_helpers_survive_zero_outlier_and_clamping() {
    let labels = vec!["a".into(), "b".into()];
    for chart in [
        svg::bar_pairs(&labels, &[0.0, 0.0], &[0.0, 0.0], 400.0, 180.0),
        svg::bar_pairs(&labels, &[1.0, 1.0e12], &[0.0, 2.0], 400.0, 180.0),
        svg::range_bar(Some(100.0), 1.0, 2.0, Some(5.0)),
        svg::range_bar(Some(-100.0), 1.0, 2.0, None),
        svg::hbar(&[0.0, 0.0], &labels),
    ] {
        assert!(!chart.contains("NaN") && !chart.contains("inf"));
    }
    let clamped = svg::range_bar(Some(1.0e12), 1.0, 2.0, None);
    assert!(clamped.contains("cx=\"280.0\"") || clamped.contains("cx=\"272.0\""));
}

#[test]
fn write_report_creates_dirs_and_real_batch_renders() {
    let dir = temp_dir("write");
    let path = dir.join("nested/deeper/report.html");
    write_report(&path, &meta(), &crafted()).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.starts_with("<!doctype html>"));
    let _ = std::fs::remove_dir_all(&dir);

    let (cfg, gen) = load();
    let spec = BatchSpec {
        n: 8,
        seed0: 77,
        ..BatchSpec::default()
    };
    let recs = run_batch(&spec, &cfg, &gen, &cfg.formations, 2).unwrap();
    let targets = Targets::embedded().unwrap();
    let v = fsim_analysis::validation::validate(&recs, &targets);
    let path = temp_dir("batch").join("report.html");
    write_report(&path, &meta(), &v).unwrap();
    let text = std::fs::read_to_string(&path).unwrap();
    assert!(text.contains("total_goals"));
    let _ = std::fs::remove_dir_all(path.parent().unwrap());
}

fn load() -> (Config, GenConfig) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let cfg = Config::load_dir(&dir).unwrap();
    let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json")).unwrap())
        .unwrap();
    (cfg, gen)
}
