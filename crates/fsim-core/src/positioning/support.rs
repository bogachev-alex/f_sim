//! Открывание под владельца мяча: ближайшие партнёры смещают якоря к точке предложения
//! на открытой стороне, не собираясь в одну точку.

use super::team::{Group, TeamSetup};
use crate::config::AttackShape;
use crate::data::STARTERS;
use glam::Vec2;
use std::sync::OnceLock;

/// Сколько направлений вокруг владельца перебирается при выборе открытой точки.
const SUPPORT_CANDIDATES: usize = 24;
/// Верхняя граница числа открывающихся (совпадает с диапазоном `support_count`).
const MAX_SUPPORTERS: usize = 5;

/// Положения игроков в системе своей команды для расчёта открывания под мяч.
#[derive(Clone, Copy)]
pub struct SupportInput<'a> {
    /// Слот владельца мяча (полевой игрок), если команда владеет.
    pub carrier: Option<usize>,
    /// Текущие положения своих игроков по слотам, система команды.
    pub mates: &'a [Vec2; STARTERS],
    /// Текущие положения соперников, система команды.
    pub opps: &'a [Vec2; STARTERS],
}

/// Смещает якоря ближайших партнёров к точке предложения; без аллокаций.
pub fn apply(
    team: &TeamSetup,
    att: &AttackShape,
    limits: [f32; 3],
    w: f32,
    input: &SupportInput,
    out: &mut [Vec2; STARTERS],
) {
    let Some(carrier) = input.carrier else {
        return;
    };
    if carrier >= STARTERS || team.slots[carrier].group == Group::Keeper {
        return;
    }
    let n = (att.support_count as usize).min(MAX_SUPPORTERS);
    let weight = att.support_weight * w.clamp(0.0, 1.0);
    if n == 0 || weight <= 0.0 {
        return;
    }
    let c = input.mates[carrier];
    let mut order = [0usize; STARTERS];
    let m = rank(team, carrier, input.mates, c, &mut order);
    let cands = candidates(c, att, input.opps, limits);
    let mut chosen = [0.0f32; MAX_SUPPORTERS];
    for (j, &slot) in order[..m.min(n)].iter().enumerate() {
        let Some(best) = pick(c, att, &cands, &chosen[..j]) else {
            continue;
        };
        chosen[j] = best.angle;
        out[slot] = out[slot].lerp(best.point, weight);
    }
}

/// Слоты полевых партнёров по возрастанию расстояния до владельца; связи — по номеру слота.
fn rank(
    team: &TeamSetup,
    carrier: usize,
    mates: &[Vec2; STARTERS],
    c: Vec2,
    order: &mut [usize; STARTERS],
) -> usize {
    let mut m = 0;
    for i in 0..STARTERS {
        if i != carrier && team.slots[i].group != Group::Keeper {
            order[m] = i;
            m += 1;
        }
    }
    order[..m].sort_unstable_by(|&a, &b| {
        mates[a]
            .distance_squared(c)
            .total_cmp(&mates[b].distance_squared(c))
            .then(a.cmp(&b))
    });
    m
}

/// Точка-кандидат вокруг владельца: направление, место и расстояние до ближайшего соперника.
#[derive(Clone, Copy, Default)]
struct Candidate {
    angle: f32,
    point: Vec2,
    open: f32,
}

/// Углы и единичные векторы направлений: одинаковы для всех вызовов, считаются однажды.
fn directions() -> &'static [(f32, Vec2); SUPPORT_CANDIDATES] {
    static DIRS: OnceLock<[(f32, Vec2); SUPPORT_CANDIDATES]> = OnceLock::new();
    DIRS.get_or_init(|| {
        core::array::from_fn(|j| {
            let angle = core::f32::consts::TAU * j as f32 / SUPPORT_CANDIDATES as f32;
            (angle, Vec2::new(libm::cosf(angle), libm::sinf(angle)))
        })
    })
}

/// Кандидаты на окружности; считаются один раз на команду, а не на каждого партнёра.
fn candidates(
    c: Vec2,
    att: &AttackShape,
    opps: &[Vec2; STARTERS],
    limits: [f32; 3],
) -> [Candidate; SUPPORT_CANDIDATES] {
    let [x_lo, x_hi, y_lim] = limits;
    let mut out = [Candidate::default(); SUPPORT_CANDIDATES];
    for (cand, &(angle, dir)) in out.iter_mut().zip(directions()) {
        let p = c + dir * att.support_dist_m;
        let point = Vec2::new(p.x.clamp(x_lo, x_hi), p.y.clamp(-y_lim, y_lim));
        // Корень один на кандидата: минимум квадратов даёт то же расстояние.
        let mut open_sq = f32::MAX;
        for o in opps {
            let d = o.distance_squared(point);
            if d < open_sq {
                open_sq = d;
            }
        }
        let open = open_sq.sqrt();
        *cand = Candidate { angle, point, open };
    }
    out
}

/// Лучшая точка предложения: сначала открытая и впереди мяча, затем просто открытая,
/// затем без ограничения по углу (когда все направления заняты соседями).
fn pick(
    c: Vec2,
    att: &AttackShape,
    cands: &[Candidate; SUPPORT_CANDIDATES],
    chosen: &[f32],
) -> Option<Candidate> {
    let sep = att.support_spread_deg.to_radians();
    let ahead = |k: &Candidate| k.point.x >= c.x - att.support_back_m;
    let apart = |k: &Candidate| chosen.iter().all(|&a| angle_gap(a, k.angle) >= sep);
    most_open(cands, |k| ahead(k) && apart(k))
        .or_else(|| most_open(cands, apart))
        .or_else(|| most_open(cands, |_| true))
}

/// Кандидат с наибольшим расстоянием до соперника; при равенстве — первый по углу.
fn most_open(
    cands: &[Candidate; SUPPORT_CANDIDATES],
    want: impl Fn(&Candidate) -> bool,
) -> Option<Candidate> {
    let mut best: Option<Candidate> = None;
    for k in cands.iter().filter(|k| want(k)) {
        if best.is_none_or(|b| k.open > b.open) {
            best = Some(*k);
        }
    }
    best
}

/// Угловое расстояние между направлениями из `0..2pi` (радианы, 0..pi).
#[inline]
fn angle_gap(a: f32, b: f32) -> f32 {
    use core::f32::consts::{PI, TAU};
    let mut d = a - b + PI;
    if d < 0.0 {
        d += TAU;
    } else if d >= TAU {
        d -= TAU;
    }
    (d - PI).abs()
}
