//! Часы матча: таймы, перерыв, добавленное время по остановкам
//! (`docs/06-match-rules.md` §3, §5, `REQ-M6-002`).

use crate::config::MatchConfig;

/// Фаза матча.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Phase {
    FirstHalf,
    HalfTime,
    SecondHalf,
    Finished,
}

/// Часы матча. Тик сквозной: второй тайм продолжается с того же тика, что и конец первого.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MatchClock {
    pub phase: Phase,
    /// Тик конца текущего тайма с добавленным временем.
    pub half_end_tick: u32,
    /// Добавленное время таймов, с.
    pub added_s: [u32; 2],
    /// Тики остановок в текущем тайме.
    pub stoppage_ticks: u32,
    /// Команда, разыгравшая мяч с центра в первом тайме.
    pub kicked_off_first: u8,
    /// Добавленное время тайма уже зафиксировано.
    pub added_fixed: [bool; 2],
}

impl MatchClock {
    /// Часы к началу первого тайма: конец тайма — `half_end_tick` без добавленного.
    pub fn new(half_end_tick: u32) -> Self {
        MatchClock {
            phase: Phase::FirstHalf,
            half_end_tick,
            added_s: [0; 2],
            stoppage_ticks: 0,
            kicked_off_first: 0,
            added_fixed: [false; 2],
        }
    }

    /// Учитывает тики остановок текущего тайма.
    pub fn accumulate(&mut self, ticks: u32) {
        self.stoppage_ticks = self.stoppage_ticks.saturating_add(ticks);
    }

    /// Номер текущего тайма: 0 или 1.
    pub fn half(&self) -> usize {
        usize::from(matches!(self.phase, Phase::SecondHalf | Phase::Finished))
    }

    /// Добавленное время по остановкам:
    /// `clamp(ceil(стоп-с · доля / 60), мин, макс)` минут.
    pub fn added_time_s(&self, cfg: &MatchConfig, hz: u32) -> u32 {
        let stoppage_s = self.stoppage_ticks as f32 / hz.max(1) as f32;
        let minutes = libm::ceilf(stoppage_s * cfg.stoppage_factor / 60.0)
            .clamp(cfg.added_min_minutes as f32, cfg.added_max_minutes as f32);
        minutes as u32 * 60
    }

    /// Фиксирует добавленное время тайма один раз и возвращает его, с.
    pub fn fix_added(&mut self, cfg: &MatchConfig, hz: u32) -> u32 {
        let k = self.half().min(1);
        if !self.added_fixed[k] {
            self.added_s[k] = self.added_time_s(cfg, hz);
            self.added_fixed[k] = true;
        }
        self.added_s[k]
    }

    /// Тайм кончается после конца с добавленным, когда мяч мёртв или ничей, либо по жёсткому
    /// стопу. До конца тайма — никогда.
    pub fn should_end_half(&self, tick: u32, dead_or_loose: bool, hard_stop_ticks: u32) -> bool {
        tick >= self.half_end_tick
            && (dead_or_loose || tick >= self.half_end_tick.saturating_add(hard_stop_ticks))
    }
}
