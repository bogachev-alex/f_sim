//! Рывки без мяча (`docs/04-off-ball.md` §4, `REQ-M5-003`): в разрез за спину, наложение и
//! открывание под пас. Запускаются в момент решения владельца мяча, длятся ограниченное время
//! и заменяют якорь бегущего. Детерминированно, без аллокаций.

use crate::config::RunsConfig;
use crate::intent::Attack;
use crate::positioning::team::TeamSetup;
use crate::team_play::SLOTS;
use glam::Vec2;

mod eval;
use eval::best_for;

/// Максимум одновременных рывков команды (совпадает с размером `runs.active`).
pub const MAX_RUNS: usize = 3;

/// Порог сравнения оценок: ничьи разрешаются по номеру слота.
pub(super) const TIE_EPS: f32 = 1e-6;

const KINDS: [RunKind; 3] = [RunKind::Behind, RunKind::Overlap, RunKind::Check];

/// Вид рывка.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RunKind {
    /// В разрез за спину защитникам.
    Behind,
    /// Наложение с фланга вперёд.
    Overlap,
    /// Открывание под пас движением к мячу.
    Check,
}

impl RunKind {
    /// Индекс вида для счётчиков `MatchStats::runs_started`.
    pub fn index(self) -> usize {
        match self {
            RunKind::Behind => 0,
            RunKind::Overlap => 1,
            RunKind::Check => 2,
        }
    }
}

/// Активный рывок: кто бежит, куда (координаты команды) и до какого тика.
#[derive(Clone, Copy, Debug)]
pub struct Run {
    pub slot: u8,
    pub kind: RunKind,
    pub target: Vec2,
    pub start_tick: u32,
    pub end_tick: u32,
}

#[derive(Clone, Copy, Debug)]
struct Recent {
    slot: u8,
    end_tick: u32,
}

/// Рывки команды: активные и недавно завершённые (окно на приём мяча).
#[derive(Clone, Debug, Default)]
pub struct TeamRuns {
    pub active: [Option<Run>; MAX_RUNS],
    recent: [Option<Recent>; MAX_RUNS],
}

impl TeamRuns {
    /// Конец всех рывков: команда потеряла мяч.
    pub fn clear(&mut self) {
        *self = TeamRuns::default();
    }

    /// Завершает активный рывок `idx` и запоминает его для окна приёма.
    pub fn finish(&mut self, idx: usize, tick: u32) {
        if let Some(run) = self.active[idx].take() {
            self.push_recent(Recent {
                slot: run.slot,
                end_tick: tick,
            });
        }
    }

    fn push_recent(&mut self, r: Recent) {
        let mut free = None;
        for (i, slot) in self.recent.iter().enumerate() {
            if slot.is_none() {
                free = Some(i);
                break;
            }
        }
        let i = free.unwrap_or_else(|| {
            let mut oldest = 0;
            for j in 1..MAX_RUNS {
                let (a, b) = (self.recent[j], self.recent[oldest]);
                if a.is_some_and(|r| b.is_none_or(|o| r.end_tick < o.end_tick)) {
                    oldest = j;
                }
            }
            oldest
        });
        self.recent[i] = Some(r);
    }

    /// Получил ли игрок `slot` мяч во время рывка или в окне `window` тиков после его конца.
    pub fn received(&mut self, slot: u8, tick: u32, window: u32) -> bool {
        for a in self.active.iter_mut() {
            if a.is_some_and(|r| r.slot == slot) {
                *a = None;
                return true;
            }
        }
        for r in self.recent.iter_mut() {
            if let Some(x) = *r {
                if x.slot == slot && tick >= x.end_tick && tick <= x.end_tick + window {
                    *r = None;
                    return true;
                }
            }
        }
        false
    }

    /// Есть ли у слота активный рывок.
    pub fn has(&self, slot: u8) -> bool {
        self.active.iter().flatten().any(|r| r.slot == slot)
    }
}

/// Вход выбора рывков: позиции в координатах команды, `X` к воротам соперника.
pub struct RunsInput<'a> {
    pub cfg: &'a RunsConfig,
    pub team: &'a TeamSetup,
    pub carrier: usize,
    pub mates: &'a [Vec2; SLOTS],
    pub opp: &'a [Vec2; SLOTS],
    /// Линия офсайда соперника в координатах команды.
    pub opp_offside_x: f32,
    pub width_m: f32,
    pub intent: Attack,
    pub tick: u32,
    pub hz: u32,
}

#[derive(Clone, Copy)]
struct Candidate {
    score: f32,
    slot: u8,
    kind: RunKind,
    target: Vec2,
}

/// Выбирает и запускает рывки при решении владельца мяча. Возвращает число новых рывков по
/// видам (порядок `RunKind::index`). Детерминированно: разрешение ничьих по номеру слота.
pub fn consider(runs: &mut TeamRuns, inp: &RunsInput) -> [u32; 3] {
    let mut started = [0u32; 3];
    let cap = (inp.cfg.max_active as usize).min(MAX_RUNS);
    let active = runs.active.iter().flatten().count();
    if active >= cap {
        return started;
    }
    let mut best = [None; 3];
    for (i, kind) in KINDS.iter().enumerate() {
        best[i] = best_for(*kind, inp, runs);
    }
    let max_new = (inp.cfg.max_new_per_decision as usize).min(MAX_RUNS);
    let mut used = [false; SLOTS];
    for _ in 0..max_new {
        if active + started.iter().sum::<u32>() as usize >= cap {
            break;
        }
        let pick = pick_best(&best, &used);
        let Some((i, _score, slot)) = pick else { break };
        let b = best[i].expect("кандидат выбран");
        if let Some(run) = make_run(b, inp) {
            if let Some(free) = runs.active.iter().position(|a| a.is_none()) {
                runs.active[free] = Some(run);
                started[i] += 1;
            }
        }
        used[slot as usize] = true;
        best[i] = None;
    }
    started
}

fn pick_best(best: &[Option<Candidate>; 3], used: &[bool; SLOTS]) -> Option<(usize, f32, u8)> {
    let mut pick: Option<(usize, f32, u8)> = None;
    for (i, c) in best.iter().enumerate() {
        let Some(c) = c else { continue };
        if used[c.slot as usize] {
            continue;
        }
        let better = match pick {
            None => true,
            Some((pi, ps, pslot)) => {
                c.score > ps + TIE_EPS
                    || ((c.score - ps).abs() <= TIE_EPS && (c.slot, i as u8) < (pslot, pi as u8))
            }
        };
        if better {
            pick = Some((i, c.score, c.slot));
        }
    }
    pick
}

fn make_run(b: Candidate, inp: &RunsInput) -> Option<Run> {
    let dur = match b.kind {
        RunKind::Behind => inp.cfg.duration_behind_s,
        RunKind::Overlap => inp.cfg.duration_overlap_s,
        RunKind::Check => inp.cfg.duration_check_s,
    };
    let ticks = (dur * inp.hz as f32).ceil().max(1.0) as u32;
    Some(Run {
        slot: b.slot,
        kind: b.kind,
        target: b.target,
        start_tick: inp.tick,
        end_tick: inp.tick + ticks,
    })
}
