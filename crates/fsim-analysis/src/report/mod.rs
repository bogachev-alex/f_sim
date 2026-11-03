//! HTML-отчёт валидации (`REQ-M7-005`): один самодостаточный файл, inline SVG, без скриптов.

pub mod html;
mod sections;
pub mod svg;

use crate::validation::Validation;
use std::path::Path;

/// Параметры прогона, попадающие в шапку и «параметры прогона» отчёта.
#[derive(Clone, Debug)]
pub struct ReportMeta {
    pub title: String,
    pub n: usize,
    pub seed0: u64,
    pub style_a: String,
    pub style_b: String,
    pub formation_a: String,
    pub formation_b: String,
    pub home: String,
    pub coach: bool,
    pub threads: usize,
    pub elapsed_s: f64,
}

impl Default for ReportMeta {
    fn default() -> Self {
        ReportMeta {
            title: "Валидация".to_string(),
            n: 0,
            seed0: 1,
            style_a: "positional".to_string(),
            style_b: "gegenpress".to_string(),
            formation_a: "4-3-3".to_string(),
            formation_b: "4-3-3".to_string(),
            home: "alternate".to_string(),
            coach: false,
            threads: 1,
            elapsed_s: 0.0,
        }
    }
}

/// Детерминированная строка страницы: одинаковый вход даёт одинаковый выход.
pub fn render_html(meta: &ReportMeta, v: &Validation) -> String {
    html::page(meta, v)
}

/// Записать отчёт, создав недостающие каталоги.
pub fn write_report(path: &Path, meta: &ReportMeta, v: &Validation) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        if !parent.as_os_str().is_empty() {
            std::fs::create_dir_all(parent)
                .map_err(|e| format!("каталог отчёта {}: {e}", parent.display()))?;
        }
    }
    std::fs::write(path, render_html(meta, v)).map_err(|e| format!("отчёт {}: {e}", path.display()))
}
