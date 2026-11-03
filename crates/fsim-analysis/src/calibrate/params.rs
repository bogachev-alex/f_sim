//! Наложение значений на файлы конфига без их изменения на диске (`REQ-M8-001`).

use super::config::{Calibration, Param};
use fsim_core::config::{Config, ConfigError, ConfigSource};
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// Конкретная правка: файл, путь и новое значение.
#[derive(Clone, Debug, PartialEq)]
pub struct Patch {
    pub file: String,
    pub path: String,
    pub value: f64,
}

/// Источник конфигов: базовый каталог плюс правки значений в памяти.
#[derive(Clone, Debug)]
pub struct OverlaySource {
    pub base_dir: PathBuf,
    pub patches: Vec<Patch>,
}

impl OverlaySource {
    /// Собрать правки из параметров и нормализованных значений `[0, 1]`.
    pub fn from_normalised(
        base_dir: &Path,
        params: &[Param],
        values: &[f64],
    ) -> Result<Self, String> {
        if params.len() != values.len() {
            return Err(format!(
                "overlay: параметров {}, значений {}",
                params.len(),
                values.len()
            ));
        }
        let patches = params
            .iter()
            .zip(values)
            .map(|(p, &v)| Patch {
                file: p.file.clone(),
                path: p.path.clone(),
                value: p.denorm(v),
            })
            .collect();
        Ok(OverlaySource {
            base_dir: base_dir.to_path_buf(),
            patches,
        })
    }

    /// Правки из абсолютных значений (для проверки начальной точки).
    pub fn from_values(base_dir: &Path, params: &[Param], values: &[f64]) -> Result<Self, String> {
        if params.len() != values.len() {
            return Err(format!(
                "overlay: параметров {}, значений {}",
                params.len(),
                values.len()
            ));
        }
        let patches = params
            .iter()
            .zip(values)
            .map(|(p, &value)| Patch {
                file: p.file.clone(),
                path: p.path.clone(),
                value,
            })
            .collect();
        Ok(OverlaySource {
            base_dir: base_dir.to_path_buf(),
            patches,
        })
    }

    /// Патчи одного файла в порядке `params`.
    fn patches_for<'a>(&'a self, path: &str) -> Vec<&'a Patch> {
        let file = if path.ends_with(".json") {
            path.to_string()
        } else {
            format!("{path}.json")
        };
        self.patches
            .iter()
            .filter(|p| file_name(&p.file) == file)
            .collect()
    }

    /// Собрать и проверить [`Config`] с текущими правками.
    pub fn build_config(&self) -> Result<Config, String> {
        Config::load_from(self).map_err(|e| e.to_string())
    }
}

fn file_name(file: &str) -> String {
    if file.ends_with(".json") {
        file.to_string()
    } else {
        format!("{file}.json")
    }
}

impl ConfigSource for OverlaySource {
    fn read(&self, path: &str) -> Result<String, ConfigError> {
        let text = std::fs::read_to_string(self.base_dir.join(path)).map_err(|source| {
            ConfigError::Io {
                file: path.into(),
                source,
            }
        })?;
        let patches = self.patches_for(path);
        if patches.is_empty() {
            return Ok(text);
        }
        let mut root: Value = serde_json::from_str(&text).map_err(|source| ConfigError::Parse {
            file: path.into(),
            source,
        })?;
        for p in patches {
            let err = |msg: String| ConfigError::Invalid {
                file: path.into(),
                msg,
            };
            set_value(&mut root, &p.path, p.value).map_err(err)?;
        }
        serde_json::to_string(&root).map_err(|source| ConfigError::Invalid {
            file: path.into(),
            msg: format!("сериализация: {source}"),
        })
    }

    fn list(&self, dir: &str) -> Result<Vec<String>, ConfigError> {
        let io = |source| ConfigError::Io {
            file: dir.into(),
            source,
        };
        let mut names = Vec::new();
        for entry in std::fs::read_dir(self.base_dir.join(dir)).map_err(io)? {
            let path = entry.map_err(io)?.path();
            if path.extension().is_some_and(|e| e == "json") {
                if let Some(stem) = path.file_stem().and_then(|s| s.to_str()) {
                    names.push(stem.to_string());
                }
            }
        }
        names.sort();
        Ok(names)
    }
}

/// Установить число по точечному пути; объекты и массивы.
pub fn set_value(root: &mut Value, path: &str, value: f64) -> Result<(), String> {
    let segs: Vec<&str> = path.split('.').collect();
    if segs.iter().any(|s| s.is_empty()) {
        return Err(format!("путь `{path}`: пустой сегмент"));
    }
    set_at(root, &segs, value, path)
}

fn set_at(node: &mut Value, segs: &[&str], value: f64, full: &str) -> Result<(), String> {
    if segs.len() == 1 {
        return set_child(node, segs[0], value, full);
    }
    let child = child_mut(node, segs[0], full)?;
    set_at(child, &segs[1..], value, full)
}

fn child_mut<'a>(node: &'a mut Value, seg: &str, full: &str) -> Result<&'a mut Value, String> {
    match node {
        Value::Object(map) => map
            .get_mut(seg)
            .ok_or_else(|| format!("путь `{full}`: нет ключа `{seg}`")),
        Value::Array(items) => {
            let i: usize = seg
                .parse()
                .map_err(|_| format!("путь `{full}`: `{seg}` не индекс массива"))?;
            items
                .get_mut(i)
                .ok_or_else(|| format!("путь `{full}`: индекс {i} вне массива"))
        }
        _ => Err(format!(
            "путь `{full}`: `{seg}` внутри не объекта и не массива"
        )),
    }
}

fn set_child(node: &mut Value, seg: &str, value: f64, full: &str) -> Result<(), String> {
    let slot = child_mut(node, seg, full)?;
    if !slot.is_number() {
        return Err(format!("путь `{full}`: значение не число"));
    }
    *slot = Value::from(value);
    Ok(())
}

/// Прочитать число по точечному пути.
pub fn get_value(root: &Value, path: &str) -> Result<f64, String> {
    let mut node = root;
    for seg in path.split('.') {
        if seg.is_empty() {
            return Err(format!("путь `{path}`: пустой сегмент"));
        }
        node = match node {
            Value::Object(map) => map
                .get(seg)
                .ok_or_else(|| format!("путь `{path}`: нет ключа `{seg}`"))?,
            Value::Array(items) => {
                let i: usize = seg
                    .parse()
                    .map_err(|_| format!("путь `{path}`: `{seg}` не индекс"))?;
                items
                    .get(i)
                    .ok_or_else(|| format!("путь `{path}`: индекс {i} вне массива"))?
            }
            _ => return Err(format!("путь `{path}`: `{seg}` внутри не объекта")),
        };
    }
    node.as_f64()
        .ok_or_else(|| format!("путь `{path}`: значение не число"))
}

/// Текущие значения параметров из каталога конфига.
pub fn initial_values(calib: &Calibration, base_dir: &Path) -> Result<Vec<f64>, String> {
    let mut files: BTreeMap<String, Value> = BTreeMap::new();
    let mut out = Vec::with_capacity(calib.params.len());
    for p in &calib.params {
        let name = file_name(&p.file);
        if !files.contains_key(&name) {
            let text = std::fs::read_to_string(base_dir.join(&name))
                .map_err(|e| format!("{name}: {e}"))?;
            let value: Value = serde_json::from_str(&text).map_err(|e| format!("{name}: {e}"))?;
            files.insert(name.clone(), value);
        }
        let value = get_value(&files[&name], &p.path).map_err(|e| format!("{}: {e}", p.file))?;
        if !(p.lo..=p.hi).contains(&value) {
            return Err(format!(
                "{}:{}: текущее {value} вне [{}, {}]",
                p.file, p.path, p.lo, p.hi
            ));
        }
        out.push(value);
    }
    Ok(out)
}
