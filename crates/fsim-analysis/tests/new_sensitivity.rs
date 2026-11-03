//! Чувствительность (`REQ-M7-006`).

use fsim_analysis::runner::BatchSpec;
use fsim_analysis::sensitivity::effect::{check, ExpectKind, Expectation, Paired};
use fsim_analysis::sensitivity::html::{render, SensitivityMeta};
use fsim_analysis::sensitivity::run::RunCtx;
use fsim_analysis::sensitivity::{
    paired, run_factor, ExpectStatus, Factor, FactorResult, FactorRow, Metric, Sensitivity,
};
use fsim_core::config::Config;
use fsim_gen::GenConfig;
use std::path::Path;

fn load() -> (Config, GenConfig) {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config");
    let cfg = Config::load_dir(&dir).unwrap();
    let gen = GenConfig::from_json(&std::fs::read_to_string(dir.join("generator.json")).unwrap())
        .unwrap();
    (cfg, gen)
}

fn base(n: usize) -> BatchSpec {
    BatchSpec {
        n,
        seed0: 11,
        ..BatchSpec::default()
    }
}

fn ctx<'a>(
    cfg: &'a Config,
    gen: &'a GenConfig,
    sens: &'a Sensitivity,
    threads: usize,
) -> RunCtx<'a> {
    RunCtx {
        cfg,
        gen_cfg: gen,
        formations: &cfg.formations,
        sens,
        threads,
    }
}

fn exp(sign: Option<&str>, min_abs: f64, max_abs: f64) -> Expectation {
    Expectation {
        metric: "goal_diff".into(),
        kind: ExpectKind::Absolute,
        sign: sign.map(str::to_string),
        min_abs,
        max_abs,
    }
}

fn p(effect: f64, ci: f64) -> Paired {
    Paired {
        low_mean: 0.0,
        high_mean: effect,
        effect,
        ci,
    }
}

#[test]
fn parser_accepts_every_name_and_reads_config_defaults() {
    let sens = Sensitivity::embedded().unwrap();
    assert_eq!(Factor::parse("home").unwrap(), Factor::Home);
    assert_eq!(Factor::parse("rain").unwrap(), Factor::Rain);
    assert_eq!(Factor::parse("fatigue").unwrap(), Factor::Fatigue);
    assert_eq!(Factor::parse("cohesion").unwrap(), Factor::Cohesion);
    assert_eq!(Factor::parse("familiarity").unwrap(), Factor::Familiarity);
    assert_eq!(
        Factor::parse("attr:pace").unwrap(),
        Factor::Attr("pace".into())
    );
    assert!(Factor::parse("attr:nonsense").is_err());
    assert_eq!(sens.defaults(&Factor::Home), (0.0, 1.0));
    assert_eq!(sens.defaults(&Factor::Rain), (0.0, 0.8));
    assert_eq!(sens.defaults(&Factor::Fatigue), (0.2, 0.75));
    assert_eq!(sens.defaults(&Factor::Cohesion), (0.2, 0.8));
    assert_eq!(
        sens.defaults(&Factor::Attr("finishing".into())),
        (0.2, 0.75)
    );
}

fn paired_effect_is_hand_computable_and_identical_arms_are_zero() {
    let r = paired(&[0.0, 2.0, 4.0], &[1.0, 4.0, 6.0]);
    assert!((r.effect - 5.0 / 3.0).abs() < 1e-9);
    assert!((r.low_mean - 2.0).abs() < 1e-9);
    let var: f64 = 1.0 / 3.0;
    assert!((r.ci - 1.96 * var.sqrt() / 3f64.sqrt()).abs() < 1e-9);
    let (cfg, gen) = load();
    let sens = Sensitivity::embedded().unwrap();
    let c = ctx(&cfg, &gen, &sens, 2);
    let same = run_factor(&Factor::Attr("pace".into()), 0.55, 0.55, &base(2), &c).unwrap();
    for row in &same.rows {
        assert_eq!(row.paired.effect, 0.0, "{}", row.metric.id());
        assert_eq!(row.paired.ci, 0.0, "{}", row.metric.id());
    }
}

#[test]
fn expectation_status_branches() {
    assert_eq!(
        check(&exp(Some("+"), 0.1, 0.5), &p(0.3, 0.05)),
        ExpectStatus::Ok
    );
    assert_eq!(
        check(&exp(Some("+"), 0.0, 0.5), &p(-0.3, 0.05)),
        ExpectStatus::WrongSign
    );
    assert_eq!(
        check(&exp(Some("+"), 0.2, 0.5), &p(0.1, 0.01)),
        ExpectStatus::TooSmall
    );
    assert_eq!(
        check(&exp(Some("+"), 0.0, 0.2), &p(0.3, 0.01)),
        ExpectStatus::TooLarge
    );
    assert_eq!(
        check(&exp(Some("+"), 0.0, 0.5), &p(0.1, 0.2)),
        ExpectStatus::Inconclusive
    );
    assert_eq!(
        check(&exp(None, 0.0, 0.5), &p(0.3, 0.01)),
        ExpectStatus::Info
    );
    let ratio = Expectation {
        metric: "goals_per_match".into(),
        kind: ExpectKind::RatioMin,
        sign: None,
        min_abs: 0.7,
        max_abs: 5.0,
    };
    let mut q = p(0.0, 0.1);
    q.low_mean = 10.0;
    q.high_mean = 8.0;
    assert_eq!(check(&ratio, &q), ExpectStatus::Ok);
    q.high_mean = 6.0;
    assert_eq!(check(&ratio, &q), ExpectStatus::TooSmall);
}

fn home_effects_do_not_depend_on_threads_or_repeats() {
    let (cfg, gen) = load();
    let sens = Sensitivity::embedded().unwrap();
    let one = run_factor(
        &Factor::Home,
        0.0,
        1.0,
        &base(8),
        &ctx(&cfg, &gen, &sens, 1),
    )
    .unwrap();
    let four = run_factor(
        &Factor::Home,
        0.0,
        1.0,
        &base(8),
        &ctx(&cfg, &gen, &sens, 4),
    )
    .unwrap();
    let again = run_factor(
        &Factor::Home,
        0.0,
        1.0,
        &base(8),
        &ctx(&cfg, &gen, &sens, 4),
    )
    .unwrap();
    assert_eq!(one, four);
    assert_eq!(four, again);
}

fn fatigue_and_attr_runs_complete() {
    let (cfg, gen) = load();
    let sens = Sensitivity::embedded().unwrap();
    let c = ctx(&cfg, &gen, &sens, 4);
    let fatigue = run_factor(&Factor::Fatigue, 0.2, 0.75, &base(8), &c).unwrap();
    assert_eq!(fatigue.factor, Factor::Fatigue);
    assert_eq!(fatigue.rows.len(), Metric::ALL.len());
    let attr = run_factor(&Factor::Attr("finishing".into()), 0.2, 0.75, &base(8), &c).unwrap();
    assert_eq!(attr.rows.len(), Metric::ALL.len());
}

/// Тяжёлые прогоны идут одним тестом, чтобы не мешать замеру пропускной способности
/// соседнего файла тестов.
#[test]
fn real_runs_are_deterministic_and_complete() {
    paired_effect_is_hand_computable_and_identical_arms_are_zero();
    home_effects_do_not_depend_on_threads_or_repeats();
    fatigue_and_attr_runs_complete();
}

fn crafted_rows() -> Vec<FactorResult> {
    let metrics = Metric::ALL;
    let mut rows = Vec::new();
    for (i, metric) in metrics.iter().enumerate() {
        rows.push(FactorRow {
            metric: *metric,
            paired: Paired {
                low_mean: i as f64,
                high_mean: i as f64 + 0.5,
                effect: 0.5,
                ci: 0.1,
            },
            expected: Some(format!("<script>{}", metric.id())),
            status: Some(ExpectStatus::Ok),
        });
    }
    vec![FactorResult {
        factor: Factor::Attr("<script>".into()),
        low: 0.2,
        high: 0.75,
        rows,
    }]
}

#[test]
fn html_contains_every_row_is_script_free_and_svg_balanced() {
    let page = render(&crafted_rows(), &SensitivityMeta::default());
    assert!(!page.contains("<script"));
    assert!(page.contains("&lt;script&gt;"));
    assert_eq!(page.matches("<svg").count(), page.matches("</svg>").count());
    assert!(page.matches("<svg").count() > 0);
    for metric in Metric::ALL {
        assert!(page.contains(metric.id()), "нет строки {}", metric.id());
        assert!(page.contains(&format!("&lt;script&gt;{}", metric.id())));
    }
}
