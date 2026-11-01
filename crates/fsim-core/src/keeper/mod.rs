//! Вратарь (`REQ-M6-007`): позиционирование на биссектрисе, выходы, навесы и ввод мяча.
//! Логика вынесена из `live_match.rs` в чистые функции и небольшие хуки.

pub mod cross;
pub mod distribution;
pub mod position;
pub mod rush;
