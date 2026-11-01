use super::*;

impl<S: FrameSink> LiveMatch<S> {
    pub(super) fn secs_to_ticks(&self, s: f32) -> u32 {
        (s * self.hz as f32).ceil() as u32
    }

    pub(super) fn nearest_outfield(&self, team: usize, p: Vec2) -> usize {
        let pl = &self.world.players;
        (1..SLOTS)
            .map(|i| team * SLOTS + i)
            .filter(|&n| !self.sent_off[n])
            .min_by(|&a, &b| {
                let (da, db) = (
                    Vec2::new(pl.pos_x[a], pl.pos_y[a]).distance_squared(p),
                    Vec2::new(pl.pos_x[b], pl.pos_y[b]).distance_squared(p),
                );
                da.partial_cmp(&db).unwrap()
            })
            // Вратаря не удаляют: хотя бы один полевой игрок остаётся.
            .unwrap_or(team * SLOTS + 1)
    }

    // ---------- вспомогательное ----------

    pub(super) fn pos(&self, n: usize) -> Vec2 {
        Vec2::new(self.world.players.pos_x[n], self.world.players.pos_y[n])
    }

    pub(super) fn vel(&self, n: usize) -> Vec2 {
        Vec2::new(self.world.players.vel_x[n], self.world.players.vel_y[n])
    }

    pub(super) fn ball2(&self) -> Vec2 {
        Vec2::new(self.world.ball_pos.x, self.world.ball_pos.y)
    }

    /// Команда, которой принадлежит фаза атаки.
    pub(super) fn possession_team(&self) -> usize {
        match self.state {
            BallState::Carried { team, .. }
            | BallState::Flight { team, .. }
            | BallState::Dead { team, .. } => team as usize,
            BallState::Loose { last_team } => last_team as usize,
        }
    }

    /// Давление соперников около игрока: сумма `1 − d/R`, нормированная.
    pub(super) fn pressure_around(&self, team: usize, p: Vec2) -> f32 {
        let r = self.dec.pressure.radius_m;
        let sum: f32 = (0..SLOTS)
            .filter(|&i| !self.sent_off[(1 - team) * SLOTS + i])
            .map(|i| (1.0 - self.pos((1 - team) * SLOTS + i).distance(p) / r).max(0.0))
            .sum();
        (sum / 1.5).min(1.0)
    }

    /// Половина длины поля, м: перевод координат команды в мировые для отладки.
    pub fn half_len(&self) -> f32 {
        self.phys.pitch.length_m * 0.5
    }
}
