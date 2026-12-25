//! Тренер в матче (`REQ-M6-008`): замены на остановке и в перерыве, сдвиг стиля по
//! счёту и анализ метрик перерыва. По умолчанию режим `Off` — тик и хэши прежние.

use super::*;
use crate::coach::subs::{BenchView, SlotView};
use crate::coach::{halftime, style, subs, CoachView, Sub};

impl<S: FrameSink> LiveMatch<S> {
    /// Включает или выключает тренера; по умолчанию `Off`.
    pub fn set_coach(&mut self, mode: CoachMode) {
        self.coach_mode = mode;
        self.coach_next_eval = self.world.tick;
    }

    fn minute(&self) -> f32 {
        self.world.tick as f32 / self.hz as f32 / 60.0
    }

    /// Стиль по счёту — раз в `eval_period_s`; замена — на любой остановке, иначе короткая
    /// остановка между оценками терялась и матч мог пройти без замен.
    pub(super) fn coach_tick(&mut self) {
        if self.coach_mode == CoachMode::Off || self.is_finished() {
            return;
        }
        if self.world.tick >= self.coach_next_eval {
            self.coach_style_eval();
        }
        if matches!(self.state, BallState::Dead { .. }) {
            for k in 0..2 {
                self.coach_sub(k, false);
            }
        }
    }

    /// Периодическая оценка стиля по счёту.
    fn coach_style_eval(&mut self) {
        self.coach_next_eval = self.world.tick + self.secs_to_ticks(self.coach_cfg.eval_period_s);
        let minute = self.minute();
        for k in 0..2 {
            let diff = self.stats.goals[k] as i32 - self.stats.goals[1 - k] as i32;
            let score = style::score_shift(minute, diff, &self.coach_base[k], &self.coach_cfg);
            let delta = self.coach_half_delta[k].combined(score);
            self.apply_style(k, delta);
            if !delta.is_zero() {
                self.stats.style_shifts[k] += 1;
            }
        }
    }

    /// Перерыв: анализ метрик один раз и бесплатное окно замены.
    pub(super) fn coach_halftime(&mut self) {
        if self.coach_mode == CoachMode::Off {
            return;
        }
        for k in 0..2 {
            let stats = self.halftime_stats(k);
            self.coach_half_delta[k] = halftime::analyze(&stats, &self.coach_cfg);
            self.stats.halftime_applied[k] = true;
        }
        for k in 0..2 {
            self.coach_sub(k, true);
        }
        self.coach_next_eval = self
            .world
            .tick
            .saturating_add(self.secs_to_ticks(self.coach_cfg.eval_period_s));
    }

    fn halftime_stats(&self, k: usize) -> halftime::HalftimeStats {
        let opp = 1 - k;
        halftime::HalftimeStats {
            opp_shots_left: self.stats.shots_left[opp],
            opp_shots_right: self.stats.shots_right[opp],
            our_tackles_won: self.stats.tackles_won[k],
            our_interceptions: self.stats.interceptions[k],
            opp_passes: self.stats.passes[opp],
            our_passes: self.stats.passes[k],
            our_shots: self.stats.shots[k],
        }
    }

    /// Снимок команды для чистого решения тренера.
    fn coach_view(&self, k: usize, halftime: bool) -> CoachView {
        let team = &self.play.teams[k];
        let mut slots = [SlotView::default(); SLOTS];
        for (i, slot) in slots.iter_mut().enumerate() {
            let n = k * SLOTS + i;
            *slot = SlotView {
                line: crate::coach::line_of(team.slots[i].pos),
                fatigue: self.dynamics.fatigue[n],
                yellow: self.yellows[n] > 0,
                sent_off: self.sent_off[n],
                attack: team.skills[i].finish,
                defend: team.skills[i].tackle,
            };
        }
        let mut bench = [None; MAX_BENCH];
        for (i, b) in team.bench.iter().take(MAX_BENCH).enumerate() {
            if !self.coach_bench_used[k][i] {
                bench[i] = Some(BenchView {
                    pos: b.pos,
                    attack: b.skills.finish,
                    defend: b.skills.tackle,
                });
            }
        }
        let opp = 1 - k;
        let mut attack = 0.0;
        let mut count = 0u32;
        for i in 1..SLOTS {
            if !self.sent_off[opp * SLOTS + i] {
                attack += self.play.teams[opp].skills[i].finish;
                count += 1;
            }
        }
        CoachView {
            minute: self.minute(),
            score_diff: self.stats.goals[k] as i32 - self.stats.goals[opp] as i32,
            opp_attack: attack / count.max(1) as f32,
            slots,
            bench,
            subs_used: self.stats.subs[k],
            windows_used: self.coach_windows[k],
            last_sub_minute: self.coach_last_sub[k],
            halftime,
        }
    }

    fn coach_sub(&mut self, k: usize, halftime: bool) -> bool {
        let view = self.coach_view(k, halftime);
        let Some(pick) = subs::choose(&view, &self.coach_cfg) else {
            return false;
        };
        self.apply_sub(k, pick, halftime);
        true
    }

    fn apply_sub(&mut self, k: usize, pick: Sub, halftime: bool) {
        let bench = self.play.teams[k].bench[pick.bench_idx];
        {
            let t = &mut self.play.teams[k];
            t.skills[pick.slot] = bench.skills;
            t.body[pick.slot] = bench.body;
            t.mental[pick.slot] = bench.mental;
            t.dyn_attrs[pick.slot] = bench.dyn_attrs;
            t.height_m[pick.slot] = bench.height_m;
            t.temperament[pick.slot] = bench.temperament;
            t.concentration[pick.slot] = bench.concentration;
            t.work_rate[pick.slot] = bench.work_rate;
            t.off_the_ball[pick.slot] = bench.off_the_ball;
            t.teamwork[pick.slot] = bench.teamwork;
            t.run_bias[pick.slot] = bench.run_bias;
        }
        self.dynamics
            .substitute(k, pick.slot, &bench, &self.dyn_cfg);
        self.dynamics.refresh_player(
            k,
            pick.slot,
            &mut self.play.teams[k],
            &mut self.world.body,
            &self.dyn_cfg,
        );
        let n = k * SLOTS + pick.slot;
        self.sent_off[n] = false;
        self.yellows[n] = 0;
        self.lockout[n] = 0;
        self.stumble[n] = 0;
        self.duel_cd[n] = 0;
        self.coach_bench_used[k][pick.bench_idx] = true;
        let minute = self.minute();
        let count = self.stats.subs[k] as usize;
        if count < SUB_LOG_LEN {
            self.stats.sub_log[k][count] = (minute as u16, pick.slot as u8, pick.bench_idx as u8);
        }
        self.stats.subs[k] = self.stats.subs[k].saturating_add(1);
        if !halftime {
            self.coach_windows[k] = self.coach_windows[k].saturating_add(1);
        }
        self.coach_last_sub[k] = Some(minute);
        self.log(|| {
            format!(
                "ЗАМЕНА команда {k} слот {} запасной {}",
                pick.slot, pick.bench_idx
            )
        });
    }

    /// Стиль = базовый стиль матча + сдвиг перерыва + сдвиг по счёту, без накопления.
    fn apply_style(&mut self, k: usize, delta: StyleDelta) {
        let base = &self.coach_base[k];
        let st = &mut self.play.teams[k].style;
        st.directness = (base.directness + delta.directness).clamp(0.0, 1.0);
        st.width_in = (base.width_in + delta.width_in).clamp(0.0, 1.0);
        st.press_intensity = (base.press_intensity + delta.press_intensity).clamp(0.0, 1.0);
        st.block_height = (base.block_height + delta.block_height).clamp(0.0, 1.0);
        st.line_height = (base.line_height + delta.line_height).clamp(0.0, 1.0);
        st.tempo = (base.tempo + delta.tempo).clamp(0.0, 1.0);
        st.compactness = (base.compactness + delta.compactness).clamp(0.0, 1.0);
    }
}
