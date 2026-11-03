//! Калибровка коэффициентов CMA-ES (`REQ-M8-001`, `docs/07-validation.md` §11).
//!
//! Инструмент не меняет движок и файлы `config/`: значения накладываются в памяти, а
//! результат пишется в `data/calibration/`.

pub mod cmaes;
pub mod config;
pub mod driver;
pub mod objective;
mod output;
pub mod params;
pub mod search;

pub use cmaes::{bound_penalty, clip_unit, CmaEs};
pub use config::{Calibration, CmaesConfig, EvalConfig, Holdout, Param, Weights};
pub use driver::{absolute, initial_norm, print_eval, Evaluator};
pub use objective::{objective, Breakdown};
pub use params::OverlaySource;
pub use search::{run_search, SearchReport};
