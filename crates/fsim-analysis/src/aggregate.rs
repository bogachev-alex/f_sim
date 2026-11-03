//! Агрегаты пакета матчей и их интервалы (`docs/07-validation.md` §1, `REQ-M7-003`).

use crate::record::MatchRecord;

/// Квантиль нормального распределения для 95% интервала.
const Z95: f64 = 1.96;

/// Точечная оценка и половина 95% доверительного интервала.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Estimate {
    pub value: f64,
    pub ci: f64,
}

/// Среднее; пустая выборка — 0.
pub fn mean(xs: &[f64]) -> f64 {
    if xs.is_empty() {
        return 0.0;
    }
    xs.iter().sum::<f64>() / xs.len() as f64
}

/// Выборочное стандартное отклонение (n − 1); при n < 2 — 0.
pub fn sample_sd(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    let m = mean(xs);
    let var = xs.iter().map(|x| (x - m) * (x - m)).sum::<f64>() / (xs.len() - 1) as f64;
    var.sqrt()
}

/// Половина 95% интервала среднего по нормальному приближению.
pub fn ci95(xs: &[f64]) -> f64 {
    if xs.len() < 2 {
        return 0.0;
    }
    Z95 * sample_sd(xs) / (xs.len() as f64).sqrt()
}

/// Интервал Уилсона для доли: (низ, верх).
pub fn wilson(p: f64, n: usize) -> (f64, f64) {
    if n == 0 {
        return (0.0, 1.0);
    }
    let n = n as f64;
    let denom = 1.0 + Z95 * Z95 / n;
    let center = (p + Z95 * Z95 / (2.0 * n)) / denom;
    let half = Z95 * (p * (1.0 - p) / n + Z95 * Z95 / (4.0 * n * n)).sqrt() / denom;
    ((center - half).max(0.0), (center + half).min(1.0))
}

fn samples(recs: &[MatchRecord], f: impl Fn(&MatchRecord) -> Option<f64>) -> Vec<f64> {
    recs.iter().filter_map(f).collect()
}

fn mean_est(xs: &[f64]) -> Option<Estimate> {
    if xs.is_empty() {
        return None;
    }
    Some(Estimate {
        value: mean(xs),
        ci: ci95(xs),
    })
}

fn prop_est(xs: &[f64]) -> Option<Estimate> {
    if xs.is_empty() {
        return None;
    }
    let p = mean(xs);
    let (lo, hi) = wilson(p, xs.len());
    Some(Estimate {
        value: p,
        ci: 0.5 * (hi - lo),
    })
}

fn both(m: &MatchRecord, f: impl Fn(&MatchRecord, usize) -> f64) -> f64 {
    f(m, 0) + f(m, 1)
}

/// Голы за матч (сумма обеих команд).
pub fn goals_per_match(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| Some(both(m, |m, k| m.goals[k] as f64))))
}

/// Доля ничьих.
pub fn draw_share(recs: &[MatchRecord]) -> Option<Estimate> {
    prop_est(&samples(recs, |m| {
        Some((m.goals[0] == m.goals[1]) as u8 as f64)
    }))
}

/// Доля побед хозяев; без домашних матчей — `None`.
pub fn home_win_share(recs: &[MatchRecord]) -> Option<Estimate> {
    let xs = samples(recs, |m| {
        m.home.map(|h| {
            let (h, a) = (h as usize, 1 - h as usize);
            (m.goals[h] > m.goals[a]) as u8 as f64
        })
    });
    prop_est(&xs)
}

/// Удары на команду за матч.
pub fn shots_per_team(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        Some(both(m, |m, k| m.shots[k] as f64) / 2.0)
    }))
}

/// Доля ударов в створ.
pub fn shots_on_target_share(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        let shots = both(m, |m, k| m.shots[k] as f64);
        (shots > 0.0).then(|| both(m, |m, k| m.shots_on_target[k] as f64) / shots)
    }))
}

/// xG за удар.
pub fn xg_per_shot(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        let shots = both(m, |m, k| m.shots[k] as f64);
        (shots > 0.0).then(|| both(m, |m, k| m.xg[k] as f64) / shots)
    }))
}

/// Передачи на команду за матч.
pub fn passes_per_team(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        Some(both(m, |m, k| m.passes[k] as f64) / 2.0)
    }))
}

/// Точность передач.
pub fn pass_accuracy(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        let passes = both(m, |m, k| m.passes[k] as f64);
        (passes > 0.0).then(|| both(m, |m, k| m.passes_ok[k] as f64) / passes)
    }))
}

/// Доля голов со стандартов.
pub fn set_piece_goal_share(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        let goals = both(m, |m, k| m.goals[k] as f64);
        (goals > 0.0).then(|| both(m, |m, k| m.set_piece_goals[k] as f64) / goals)
    }))
}

/// Фолы за матч.
pub fn fouls_per_match(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| Some(both(m, |m, k| m.fouls[k] as f64))))
}

/// Жёлтые карточки за матч.
pub fn yellows_per_match(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        Some(both(m, |m, k| m.yellows[k] as f64))
    }))
}

/// Офсайды за матч.
pub fn offsides_per_match(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        Some(both(m, |m, k| m.offsides[k] as f64))
    }))
}

/// Угловые за матч.
pub fn corners_per_match(recs: &[MatchRecord]) -> Option<Estimate> {
    mean_est(&samples(recs, |m| {
        Some(both(m, |m, k| m.corners[k] as f64))
    }))
}

/// Агрегат по идентификатору из `config/targets.json`.
pub fn estimate(id: &str, recs: &[MatchRecord]) -> Option<Estimate> {
    match id {
        "goals_per_match" => goals_per_match(recs),
        "draw_share" => draw_share(recs),
        "home_win_share" => home_win_share(recs),
        "shots_per_team" => shots_per_team(recs),
        "shots_on_target_share" => shots_on_target_share(recs),
        "xg_per_shot" => xg_per_shot(recs),
        "passes_per_team" => passes_per_team(recs),
        "pass_accuracy" => pass_accuracy(recs),
        "set_piece_goal_share" => set_piece_goal_share(recs),
        "fouls_per_match" => fouls_per_match(recs),
        "yellows_per_match" => yellows_per_match(recs),
        "offsides_per_match" => offsides_per_match(recs),
        "corners_per_match" => corners_per_match(recs),
        _ => None,
    }
}
