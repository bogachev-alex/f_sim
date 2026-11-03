//! Параллельный пакетный прогон матчей (`REQ-M7-003`).

use crate::record::MatchRecord;
use fsim_core::attrs::Attr;
use fsim_core::coach::CoachMode;
use fsim_core::config::{Config, Formations};
use fsim_core::context::MatchContext;
use fsim_core::data::{Squad, STARTERS};
use fsim_core::live_match::LiveMatch;
use fsim_core::positioning::team::TeamSetup;
use fsim_core::sink::NoopSink;
use fsim_core::world::PLAYERS;
use fsim_gen::{generate_equal_pair, GenConfig};
use rayon::prelude::*;

/// Кто играет дома.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HomeMode {
    None,
    /// Чётные индексы матчей — дома A, нечётные — B.
    Alternate,
    A,
    B,
}

/// Правка одного фактора для пары одинаковых составов (`REQ-M7-006`).
///
/// Нейтральное значение `Default` ничего не меняет: старые пакетные прогоны не зависят
/// от появления поля в [`BatchSpec`].
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Tweak {
    /// Дождь 0–1 для контекста матча.
    pub rain: Option<f32>,
    /// Атрибут всех игроков A и его значение.
    pub attr: Option<(Attr, f32)>,
    /// Сыгранность команды A.
    pub cohesion: Option<f32>,
    /// Знакомство A с тактикой.
    pub familiarity: Option<f32>,
    /// Заполненность трибун 0–1 для контекста матча.
    pub crowd: Option<f32>,
}

impl Tweak {
    /// Применить правку к составу A до сборки [`TeamSetup`].
    pub fn apply_squad(&self, squad: &mut Squad) {
        if let Some((attr, value)) = self.attr {
            for p in &mut squad.players {
                p.attrs[attr as usize] = value.clamp(0.0, 1.0);
            }
        }
    }

    /// Применить правку к готовой тактической заготовке A.
    pub fn apply_setup(&self, setup: &mut TeamSetup) {
        if let Some(v) = self.cohesion {
            setup.cohesion = v;
        }
        if let Some(v) = self.familiarity {
            setup.familiarity = v;
        }
    }

    /// Применить правку к контексту матча.
    pub fn apply_context(&self, ctx: &mut MatchContext) {
        if let Some(v) = self.rain {
            ctx.rain = v;
        }
        if let Some(v) = self.crowd {
            ctx.crowd_fill = v;
        }
    }
}

/// Параметры пакета.
#[derive(Clone, Debug)]
pub struct BatchSpec {
    pub n: usize,
    pub seed0: u64,
    pub style_a: String,
    pub style_b: String,
    pub formation_a: String,
    pub formation_b: String,
    pub quality: Option<f32>,
    pub home: HomeMode,
    pub coach: bool,
    pub tweak: Tweak,
}

impl Default for BatchSpec {
    fn default() -> Self {
        BatchSpec {
            n: 200,
            seed0: 1,
            style_a: "positional".into(),
            style_b: "gegenpress".into(),
            formation_a: "4-3-3".into(),
            formation_b: "4-3-3".into(),
            quality: None,
            home: HomeMode::Alternate,
            coach: false,
            tweak: Tweak::default(),
        }
    }
}

impl BatchSpec {
    fn home_of(&self, i: usize) -> Option<u8> {
        match self.home {
            HomeMode::None => None,
            HomeMode::Alternate => Some((i % 2) as u8),
            HomeMode::A => Some(0),
            HomeMode::B => Some(1),
        }
    }
}

/// Сыграть `spec.n` полных матчей. Результат упорядочен по индексу матча и не зависит от
/// числа потоков.
pub fn run_batch(
    spec: &BatchSpec,
    cfg: &Config,
    gen_cfg: &GenConfig,
    formations: &Formations,
    threads: usize,
) -> Result<Vec<MatchRecord>, String> {
    if spec.n == 0 {
        return Ok(Vec::new());
    }
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(threads.max(1))
        .build()
        .map_err(|e| format!("пул потоков: {e}"))?;
    pool.install(|| {
        (0..spec.n)
            .into_par_iter()
            .map(|i| play_one(spec, cfg, gen_cfg, formations, i))
            .collect()
    })
}

fn play_one(
    spec: &BatchSpec,
    cfg: &Config,
    gen_cfg: &GenConfig,
    formations: &Formations,
    i: usize,
) -> Result<MatchRecord, String> {
    let seed = spec.seed0.wrapping_add(i as u64);
    let (mut a, b) =
        generate_equal_pair(gen_cfg, formations, seed, &spec.formation_a, spec.quality)
            .map_err(|e| e.to_string())?;
    // `generate_equal_pair` задаёт одну схему; для второй схемы берём ту же пару, но B
    // генерируем с его схемой (тот же посев игроков).
    let b = if spec.formation_b == spec.formation_a {
        b
    } else {
        generate_equal_pair(gen_cfg, formations, seed, &spec.formation_b, spec.quality)
            .map_err(|e| e.to_string())?
            .1
    };
    spec.tweak.apply_squad(&mut a);
    let style_a = cfg
        .styles
        .get(&spec.style_a)
        .ok_or_else(|| format!("стиль `{}` не найден", spec.style_a))?;
    let style_b = cfg
        .styles
        .get(&spec.style_b)
        .ok_or_else(|| format!("стиль `{}` не найден", spec.style_b))?;
    let mut ta = TeamSetup::from_squad(cfg, &a, style_a)?;
    spec.tweak.apply_setup(&mut ta);
    let tb = TeamSetup::from_squad(cfg, &b, style_b)?;
    let pos = slot_positions(&ta, &tb);
    let mut ctx = cfg.context.default;
    ctx.home = spec.home_of(i);
    spec.tweak.apply_context(&mut ctx);
    let mut m = LiveMatch::with_context(seed, cfg, [ta, tb], ctx, NoopSink);
    if spec.coach {
        m.set_coach(CoachMode::On);
    }
    m.run_full();
    Ok(MatchRecord::from_match(&m, seed, ctx.home, pos))
}

/// Позиции стартовых слотов обеих команд; замена сохраняет позицию слота.
fn slot_positions(a: &TeamSetup, b: &TeamSetup) -> [u8; PLAYERS] {
    let mut pos = [0u8; PLAYERS];
    for (team, setup) in [a, b].into_iter().enumerate() {
        for (slot, s) in setup.slots.iter().take(STARTERS).enumerate() {
            pos[team * STARTERS + slot] = s.pos as u8;
        }
    }
    pos
}
