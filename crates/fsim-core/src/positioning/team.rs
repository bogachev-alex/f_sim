//! Настройка команды для позиционирования: слоты схемы, роли, стиль, личные параметры игроков.

use crate::attrs::{Attr, ATTR_COUNT};
use crate::config::{
    Config, FullbackRole, PhaseOffset, Style, FULLBACK_ROLE_INVERTED, FULLBACK_ROLE_OVERLAPPING,
    FULLBACK_ROLE_STAY,
};
use crate::curves::CurveSet;
use crate::data::{PlayerData, Position, Squad, STARTERS};
use crate::dynamics::DynAttrs;
use crate::physics::body::BodyParams;
use crate::skills::{Mental, Skills};

/// Линия, к которой относится игрок.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Group {
    Keeper,
    /// Центральные и фланговые защитники и «крылья»: согласуют линию обороны.
    Back,
    Other,
}

#[derive(Clone, Debug)]
pub struct SlotShape {
    pub pos: Position,
    pub group: Group,
    /// Базовая точка в метрах в системе команды.
    pub x: f32,
    pub y: f32,
    /// Глубина слота между линией защитников (0) и самым передним игроком (1).
    pub depth: f32,
    pub attack: PhaseOffset,
    pub defense: PhaseOffset,
    pub role: String,
}

#[derive(Clone, Debug)]
pub struct TeamSetup {
    pub style: Style,
    pub formation: String,
    pub slots: Vec<SlotShape>,
    pub body: [BodyParams; STARTERS],
    /// Эффективные (после кривых) значения 0–1.
    pub concentration: [f32; STARTERS],
    pub work_rate: [f32; STARTERS],
    /// `off_the_ball` после кривых: частота и качество рывков без мяча.
    pub off_the_ball: [f32; STARTERS],
    pub teamwork: [f32; STARTERS],
    /// Веса рывков роли по слотам: [за спину, наложение, открывание].
    pub run_bias: [[f32; 3]; STARTERS],
    pub skills: [Skills; STARTERS],
    /// Рост игрока, м: для верховой борьбы и стандартов.
    pub height_m: [f32; STARTERS],
    pub mental: [Mental; STARTERS],
    /// Дополнительные атрибуты динамики после кривых: усталость, форма, лидерство.
    pub dyn_attrs: [DynAttrs; STARTERS],
    /// Черта `temperament`: склонность к грубым действиям под давлением.
    pub temperament: [f32; STARTERS],
    pub cohesion: f32,
    pub familiarity: f32,
    /// Запасные: игроки состава после первых `STARTERS`; у `uniform` пусто.
    pub bench: Vec<BenchPlayer>,
}

/// Позиции синтетической скамейки по кругу индексов.
const BENCH_POSITIONS: [Position; 7] = [
    Position::GK,
    Position::CB,
    Position::FB,
    Position::DM,
    Position::CM,
    Position::W,
    Position::ST,
];

/// Сдвиг всех атрибутов запасного от индекса: малый детерминированный разброс.
const BENCH_VALUE_SHIFT: [f32; 7] = [0.0, 0.02, -0.02, 0.01, -0.01, 0.015, -0.015];

/// Запасной с теми же производными значениями, что и слот стартового состава.
#[derive(Clone, Copy, Debug)]
pub struct BenchPlayer {
    pub pos: Position,
    pub skills: Skills,
    pub body: BodyParams,
    pub mental: Mental,
    pub dyn_attrs: DynAttrs,
    pub height_m: f32,
    pub temperament: f32,
    pub concentration: f32,
    pub work_rate: f32,
    pub off_the_ball: f32,
    pub teamwork: f32,
    pub run_bias: [f32; 3],
}

/// Производные значения одного игрока из атрибутов: одинаково для старта и скамейки.
struct Derived {
    body: BodyParams,
    concentration: f32,
    work_rate: f32,
    off_the_ball: f32,
    teamwork: f32,
    skills: Skills,
    mental: Mental,
    dyn_attrs: DynAttrs,
    temperament: f32,
}

fn derive(cfg: &Config, curves: &CurveSet, attrs: &[f32; ATTR_COUNT]) -> Derived {
    let e = |a: Attr| curves.eval(a, attrs[a as usize]);
    Derived {
        body: BodyParams::from_attrs(attrs, curves, &cfg.physics),
        concentration: e(Attr::concentration),
        work_rate: e(Attr::work_rate),
        off_the_ball: e(Attr::off_the_ball),
        teamwork: e(Attr::teamwork),
        skills: Skills::from_attrs(attrs, curves, &cfg.composites),
        mental: Mental::from_attrs(attrs, curves),
        dyn_attrs: DynAttrs {
            stamina: e(Attr::stamina),
            natural_fitness: e(Attr::natural_fitness),
            recovery: e(Attr::recovery),
            consistency: e(Attr::consistency),
            big_matches: e(Attr::big_matches),
            pressure_handling: e(Attr::pressure_handling),
            leadership: e(Attr::leadership),
        },
        temperament: e(Attr::temperament),
    }
}

fn group_of(pos: Position) -> Group {
    match pos {
        Position::GK => Group::Keeper,
        Position::CB | Position::FB | Position::WB => Group::Back,
        _ => Group::Other,
    }
}

/// Роль слота: фланговые защитники берут роль из стиля, остальные играют свою.
fn resolve_role<'a>(style: &Style, pos: Position, slot_role: &'a str) -> &'a str {
    if pos != Position::FB {
        return slot_role;
    }
    match style.fullback_role {
        FullbackRole::Overlapping => FULLBACK_ROLE_OVERLAPPING,
        FullbackRole::Inverted => FULLBACK_ROLE_INVERTED,
        FullbackRole::Stay => FULLBACK_ROLE_STAY,
    }
}

impl TeamSetup {
    /// Коммуникация линии 0–1: среднее `teamwork` игроков и сыгранность команды
    /// (`docs/04-off-ball.md` §2, передача опеки).
    pub fn communication(&self) -> f32 {
        let tw = self.teamwork.iter().sum::<f32>() / STARTERS as f32;
        0.5 * (tw + self.cohesion)
    }

    /// Команда из состава: схема и роли из конфига, параметры игроков из атрибутов.
    pub fn from_squad(cfg: &Config, squad: &Squad, style: &Style) -> Result<TeamSetup, String> {
        let attrs: Vec<[f32; ATTR_COUNT]> = squad
            .players
            .iter()
            .take(STARTERS)
            .map(|p| p.attrs_array())
            .collect();
        Self::build(cfg, &squad.formation, style, &attrs, Some(squad))
    }

    /// Команда из одинаковых игроков: для тестов, CLI и сценариев без составов.
    pub fn uniform(
        cfg: &Config,
        formation: &str,
        style: &Style,
        value: f32,
    ) -> Result<TeamSetup, String> {
        let attrs = vec![[value; ATTR_COUNT]; STARTERS];
        Self::build(cfg, formation, style, &attrs, None)
    }

    /// Как `uniform`, плюс синтетическая скамейка: позиции и сдвиги атрибутов ниже идут по
    /// кругу индексов запаса, поэтому состав воспроизводится от одного числа `value`.
    pub fn uniform_with_bench(
        cfg: &Config,
        formation: &str,
        style: &Style,
        value: f32,
        bench_n: usize,
    ) -> Result<TeamSetup, String> {
        let mut team = Self::uniform(cfg, formation, style, value)?;
        let curves = CurveSet::build(&cfg.curves).map_err(|e| e.to_string())?;
        for i in 0..bench_n {
            let pos = BENCH_POSITIONS[i % BENCH_POSITIONS.len()];
            let v = (value + BENCH_VALUE_SHIFT[i % BENCH_VALUE_SHIFT.len()]).clamp(0.0, 1.0);
            let d = derive(cfg, &curves, &[v; ATTR_COUNT]);
            let run_bias = team
                .slots
                .iter()
                .position(|s| s.pos == pos)
                .map_or([1.0; 3], |slot| team.run_bias[slot]);
            team.bench.push(BenchPlayer {
                pos,
                skills: d.skills,
                body: d.body,
                mental: d.mental,
                dyn_attrs: d.dyn_attrs,
                height_m: cfg.aerial.default_height_m,
                temperament: d.temperament,
                concentration: d.concentration,
                work_rate: d.work_rate,
                off_the_ball: d.off_the_ball,
                teamwork: d.teamwork,
                run_bias,
            });
        }
        Ok(team)
    }

    fn build(
        cfg: &Config,
        formation: &str,
        style: &Style,
        attrs: &[[f32; ATTR_COUNT]],
        squad: Option<&Squad>,
    ) -> Result<TeamSetup, String> {
        let slots = cfg
            .formations
            .0
            .get(formation)
            .ok_or_else(|| format!("схема `{formation}` не найдена"))?;
        if attrs.len() != STARTERS {
            return Err(format!(
                "нужно {STARTERS} стартовых игроков, получено {}",
                attrs.len()
            ));
        }
        let curves = CurveSet::build(&cfg.curves).map_err(|e| e.to_string())?;
        let (len, wid) = (cfg.physics.pitch.length_m, cfg.physics.pitch.width_m);

        // Глубина слотов: линия защитников (центральные и фланговые) и самый передний игрок.
        let back_xs: Vec<f32> = slots
            .iter()
            .filter(|s| matches!(s.pos, Position::CB | Position::FB))
            .map(|s| s.x * len)
            .collect();
        let x_ref = back_xs.iter().sum::<f32>() / back_xs.len().max(1) as f32;
        let x_front = slots
            .iter()
            .filter(|s| s.pos != Position::GK)
            .map(|s| s.x * len)
            .fold(f32::MIN, f32::max);
        let span = (x_front - x_ref).max(1e-3);

        let mut shapes = Vec::with_capacity(STARTERS);
        let mut run_bias = [[1.0; 3]; STARTERS];
        for (i, s) in slots.iter().enumerate() {
            let role_id = match squad {
                Some(sq) => resolve_role(style, s.pos, &sq.players[i].role).to_string(),
                None => resolve_role(style, s.pos, &s.role).to_string(),
            };
            let role = cfg
                .roles
                .get(&role_id)
                .ok_or_else(|| format!("роль `{role_id}` не найдена"))?;
            let x = s.x * len;
            run_bias[i] = [
                role.run_bias.behind,
                role.run_bias.overlap,
                role.run_bias.check,
            ];
            shapes.push(SlotShape {
                pos: s.pos,
                group: group_of(s.pos),
                x,
                y: (s.y - 0.5) * wid,
                depth: (x - x_ref) / span,
                attack: role.attack,
                defense: role.defense,
                role: role_id,
            });
        }

        let mut body = [BodyParams {
            max_speed: 0.0,
            accel: 0.0,
            decel: 0.0,
            lat_accel: 0.0,
        }; STARTERS];
        let mut concentration = [0.0; STARTERS];
        let mut work_rate = [0.0; STARTERS];
        let mut off_the_ball = [0.0; STARTERS];
        let mut teamwork = [0.0; STARTERS];
        let mut skills = [Skills::default(); STARTERS];
        let mut height_m = [cfg.aerial.default_height_m; STARTERS];
        let mut mental = [Mental::default(); STARTERS];
        let mut dyn_attrs = [DynAttrs::default(); STARTERS];
        let mut temperament = [0.0; STARTERS];
        for i in 0..STARTERS {
            let d = derive(cfg, &curves, &attrs[i]);
            body[i] = d.body;
            concentration[i] = d.concentration;
            work_rate[i] = d.work_rate;
            off_the_ball[i] = d.off_the_ball;
            teamwork[i] = d.teamwork;
            skills[i] = d.skills;
            if let Some(sq) = squad {
                height_m[i] = sq.players[i].height_cm / 100.0;
            }
            mental[i] = d.mental;
            temperament[i] = d.temperament;
            dyn_attrs[i] = d.dyn_attrs;
        }
        let bench = match squad {
            Some(sq) => bench_from_squad(cfg, &curves, style, &sq.players[STARTERS..])?,
            None => Vec::new(),
        };
        Ok(TeamSetup {
            style: style.clone(),
            formation: formation.to_string(),
            slots: shapes,
            body,
            concentration,
            work_rate,
            off_the_ball,
            teamwork,
            run_bias,
            skills,
            height_m,
            mental,
            dyn_attrs,
            temperament,
            cohesion: cfg.positioning.line.default_cohesion,
            familiarity: cfg.positioning.line.default_familiarity,
            bench,
        })
    }
}

/// Запасные из остатка состава; роль берётся из данных игрока и проверяется по позиции.
fn bench_from_squad(
    cfg: &Config,
    curves: &CurveSet,
    style: &Style,
    players: &[PlayerData],
) -> Result<Vec<BenchPlayer>, String> {
    let mut bench = Vec::with_capacity(players.len());
    for p in players {
        let attrs = p.attrs_array();
        let d = derive(cfg, curves, &attrs);
        let role_id = resolve_role(style, p.position, &p.role);
        let role = cfg
            .roles
            .get(role_id)
            .ok_or_else(|| format!("роль `{role_id}` не найдена"))?;
        bench.push(BenchPlayer {
            pos: p.position,
            skills: d.skills,
            body: d.body,
            mental: d.mental,
            dyn_attrs: d.dyn_attrs,
            height_m: p.height_cm / 100.0,
            temperament: d.temperament,
            concentration: d.concentration,
            work_rate: d.work_rate,
            off_the_ball: d.off_the_ball,
            teamwork: d.teamwork,
            run_bias: [
                role.run_bias.behind,
                role.run_bias.overlap,
                role.run_bias.check,
            ],
        });
    }
    Ok(bench)
}
