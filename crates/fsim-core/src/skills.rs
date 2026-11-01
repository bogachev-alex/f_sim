//! Эффективные навыки: композиты из атрибутов через кривые отклика (`docs/01-data-model.md`
//! §1, §3). Модификаторы формы дня, уверенности, усталости и контекста появятся на M6.

use crate::attrs::{Attr, Attrs};
use crate::config::Composites;
use crate::curves::CurveSet;

/// Навыки одного игрока, 0–1.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Skills {
    pub short_pass: f32,
    pub long_pass: f32,
    pub cross: f32,
    pub control: f32,
    pub dribble: f32,
    pub finish: f32,
    pub long_shot: f32,
    /// Стандартные положения: штрафные (`REQ-M6-006`).
    pub free_kick: f32,
    /// Пенальти (`REQ-M6-006`).
    pub penalty: f32,
    pub tackle: f32,
    pub aerial: f32,
    pub shield: f32,
    pub awareness: f32,
    pub press_resist: f32,
    pub gk_shot_stop: f32,
    /// Игра на выходе и на навесах (`REQ-M6-007`): `aerial_command`, `handling`, позиция.
    pub gk_command: f32,
    /// Выходы один на один: `rushing_out`, `one_on_ones`, `reflexes`.
    pub gk_rush: f32,
    /// Ввод мяча: `kicking`, `throwing`, `passing`.
    pub gk_distribution: f32,
    /// Удар ногой вратаря (сырой атрибут), 0–1.
    pub kicking: f32,
    /// Бросок рукой вратаря (сырой атрибут), 0–1.
    pub throwing: f32,
    /// Позиционная игра вратаря (сырой атрибут), 0–1.
    pub gk_positioning: f32,
}

/// Ментальные значения и черты, которые читают решения (после кривых отклика).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Mental {
    pub vision: f32,
    pub decisions: f32,
    pub composure: f32,
    pub anticipation: f32,
    pub aggression: f32,
    pub bravery: f32,
    pub flair: f32,
    pub balance: f32,
    pub strength: f32,
}

impl Skills {
    pub fn from_attrs(attrs: &Attrs, curves: &CurveSet, composites: &Composites) -> Skills {
        let comp = |name: &str| -> f32 {
            composites.0[name]
                .iter()
                .map(|(attr, w)| {
                    let a = Attr::from_name(attr).expect("атрибуты проверены при загрузке");
                    w * curves.eval(a, attrs[a as usize])
                })
                .sum()
        };
        let special = |m: &std::collections::BTreeMap<String, f32>| -> f32 {
            m.iter()
                .map(|(attr, w)| {
                    let a = Attr::from_name(attr).expect("атрибуты проверены при загрузке");
                    w * curves.eval(a, attrs[a as usize])
                })
                .sum()
        };
        Skills {
            short_pass: comp("short_pass"),
            long_pass: comp("long_pass"),
            cross: comp("cross"),
            control: comp("control"),
            dribble: comp("dribble"),
            finish: comp("finish"),
            long_shot: comp("long_shot"),
            free_kick: special(&composites.1),
            penalty: special(&composites.2),
            tackle: comp("tackle"),
            aerial: comp("aerial"),
            shield: comp("shield"),
            awareness: comp("awareness"),
            press_resist: comp("press_resist"),
            gk_shot_stop: comp("gk_shot_stop"),
            gk_command: special(&composites.3),
            gk_rush: special(&composites.4),
            gk_distribution: special(&composites.5),
            kicking: curves.eval(Attr::kicking, attrs[Attr::kicking as usize]),
            throwing: curves.eval(Attr::throwing, attrs[Attr::throwing as usize]),
            gk_positioning: curves.eval(Attr::gk_positioning, attrs[Attr::gk_positioning as usize]),
        }
    }
}

impl Mental {
    pub fn from_attrs(attrs: &Attrs, curves: &CurveSet) -> Mental {
        let e = |a: Attr| curves.eval(a, attrs[a as usize]);
        Mental {
            vision: e(Attr::vision),
            decisions: e(Attr::decisions),
            composure: e(Attr::composure),
            anticipation: e(Attr::anticipation),
            aggression: e(Attr::aggression),
            bravery: e(Attr::bravery),
            flair: e(Attr::flair),
            balance: e(Attr::balance),
            strength: e(Attr::strength),
        }
    }
}

fn clamp01(x: f32) -> f32 {
    x.clamp(0.0, 1.0)
}

impl Skills {
    /// Все навыки, умноженные на общий модификатор и обрезанные по 0–1.
    pub fn scaled(self, m: f32) -> Skills {
        Skills {
            short_pass: clamp01(self.short_pass * m),
            long_pass: clamp01(self.long_pass * m),
            cross: clamp01(self.cross * m),
            control: clamp01(self.control * m),
            dribble: clamp01(self.dribble * m),
            finish: clamp01(self.finish * m),
            long_shot: clamp01(self.long_shot * m),
            free_kick: clamp01(self.free_kick * m),
            penalty: clamp01(self.penalty * m),
            tackle: clamp01(self.tackle * m),
            aerial: clamp01(self.aerial * m),
            shield: clamp01(self.shield * m),
            awareness: clamp01(self.awareness * m),
            press_resist: clamp01(self.press_resist * m),
            gk_shot_stop: clamp01(self.gk_shot_stop * m),
            gk_command: clamp01(self.gk_command * m),
            gk_rush: clamp01(self.gk_rush * m),
            gk_distribution: clamp01(self.gk_distribution * m),
            kicking: clamp01(self.kicking * m),
            throwing: clamp01(self.throwing * m),
            gk_positioning: clamp01(self.gk_positioning * m),
        }
    }
}

impl Mental {
    /// Все ментальные значения, умноженные на общий модификатор и обрезанные по 0–1.
    pub fn scaled(self, m: f32) -> Mental {
        Mental {
            vision: clamp01(self.vision * m),
            decisions: clamp01(self.decisions * m),
            composure: clamp01(self.composure * m),
            anticipation: clamp01(self.anticipation * m),
            aggression: clamp01(self.aggression * m),
            bravery: clamp01(self.bravery * m),
            flair: clamp01(self.flair * m),
            balance: clamp01(self.balance * m),
            strength: clamp01(self.strength * m),
        }
    }
}
