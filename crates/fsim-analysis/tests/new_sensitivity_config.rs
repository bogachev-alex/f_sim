//! Конфиг чувствительности (`REQ-M7-006`).

use fsim_analysis::sensitivity::{Factor, Sensitivity};
use std::path::Path;

const FACTORS: &str = r#"
 "home":{"low":0.0,"high":1.0,"expectations":[]},
 "rain":{"low":0.0,"high":0.8,"expectations":[]},
 "fatigue":{"low":0.2,"high":0.75,"expectations":[]},
 "cohesion":{"low":0.2,"high":0.8,"expectations":[]},
 "familiarity":{"low":0.2,"high":0.8,"expectations":[]}"#;

fn small_json(extra_factors: &str, root_extra: &str, exp: &str) -> String {
    format!(
        r#"{{"default_low":0.2,"default_high":0.75,"factors":{{{FACTORS}{extra_factors}}},"attr_expectations":[{exp}],"neutral_attrs":[]{root_extra}}}"#
    )
}

#[test]
fn embedded_config_parses_and_attrs_exist() {
    let sens = Sensitivity::embedded().unwrap();
    let attrs: serde_json::Value = serde_json::from_str(
        &std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("../../config/attributes.json"),
        )
        .unwrap(),
    )
    .unwrap();
    let names: Vec<&str> = attrs
        .as_object()
        .unwrap()
        .values()
        .flat_map(|v| v.as_array().unwrap())
        .map(|v| v.as_str().unwrap())
        .collect();
    for name in &names {
        assert!(Factor::parse(&format!("attr:{name}")).is_ok());
        let (lo, hi) = sens.defaults(&Factor::Attr((*name).to_string()));
        assert!((0.0..=1.0).contains(&lo) && (0.0..=1.0).contains(&hi));
    }
    assert!(Sensitivity::from_json(&small_json(
        "",
        "",
        r#"{"metric":"goal_diff","sign":"+","min_abs":0.0,"max_abs":1.0}"#
    ))
    .is_ok());
}

#[test]
fn malformed_config_is_rejected() {
    let good = r#"{"metric":"goal_diff","sign":"+","min_abs":0.0,"max_abs":1.0}"#;
    let unknown_field = small_json("", r#","bogus":1"#, good);
    assert!(Sensitivity::from_json(&unknown_field).is_err());
    let bad_range = small_json(
        "",
        "",
        r#"{"metric":"goal_diff","sign":"+","min_abs":2.0,"max_abs":1.0}"#,
    );
    assert!(Sensitivity::from_json(&bad_range).is_err());
    let unknown_factor = small_json(
        r#","bogus":{"low":0.1,"high":0.2,"expectations":[]}"#,
        "",
        good,
    );
    assert!(Sensitivity::from_json(&unknown_factor).is_err());
}
