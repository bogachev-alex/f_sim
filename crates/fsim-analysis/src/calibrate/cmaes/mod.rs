//! CMA-ES по формулам Hansen (2016): взвешенная рекомбинация, пути, ранг-1 и ранг-mu,
//! управление шагом и разложение ковариации Якоби (`REQ-M8-001`).

pub mod eigen;
pub mod rng;

use rng::Rng;
use serde::{Deserialize, Serialize};

/// Состояние оптимизатора; целиком пишется в чекпоинт.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CmaEs {
    pub n: usize,
    pub lambda: usize,
    pub mu: usize,
    pub generation: u64,
    pub sigma: f64,
    pub mean: Vec<f64>,
    pub pc: Vec<f64>,
    pub ps: Vec<f64>,
    pub cov: Vec<Vec<f64>>,
    pub b: Vec<Vec<f64>>,
    pub d: Vec<f64>,
    weights: Vec<f64>,
    mueff: f64,
    cc: f64,
    cs: f64,
    c1: f64,
    cmu: f64,
    damps: f64,
    chi_n: f64,
    rng: Rng,
    /// Кандидаты последнего `ask`; не нужны после `tell`, но переживают чекпоинт.
    #[serde(default)]
    last_candidates: Vec<Vec<f64>>,
}

impl CmaEs {
    /// Новый поиск из точки `x0` (в нормированном `[0, 1]`).
    pub fn new(x0: &[f64], lambda: usize, sigma0: f64, seed: u64) -> Self {
        let n = x0.len();
        let lambda = lambda.max(4);
        let mu = lambda / 2;
        let weights = weights(mu);
        let sum_w2: f64 = weights.iter().map(|w| w * w).sum();
        let mueff = 1.0 / sum_w2;
        let nf = n as f64;
        let cc = (4.0 + mueff / nf) / (nf + 4.0 + 2.0 * mueff / nf);
        let cs = (mueff + 2.0) / (nf + mueff + 5.0);
        let c1 = 2.0 / ((nf + 1.3).powi(2) + mueff);
        let cmu = (1.0 - c1).min(2.0 * (mueff - 2.0 + 1.0 / mueff) / ((nf + 2.0).powi(2) + mueff));
        let damps = 1.0 + 2.0 * ((mueff - 1.0) / (nf + 1.0)).sqrt().max(0.0) - 1.0 + cs;
        let chi_n = nf.sqrt() * (1.0 - 1.0 / (4.0 * nf) + 1.0 / (21.0 * nf * nf));
        CmaEs {
            n,
            lambda,
            mu,
            generation: 0,
            sigma: sigma0,
            mean: x0.to_vec(),
            pc: vec![0.0; n],
            ps: vec![0.0; n],
            cov: identity(n),
            b: identity(n),
            d: vec![1.0; n],
            weights,
            mueff,
            cc,
            cs,
            c1,
            cmu,
            damps,
            chi_n,
            rng: Rng::new(seed),
            last_candidates: Vec::new(),
        }
    }

    /// `lambda` кандидатов до клиппинга в `[0, 1]`.
    #[allow(clippy::needless_range_loop)]
    pub fn ask(&mut self) -> Vec<Vec<f64>> {
        let cands: Vec<Vec<f64>> = (0..self.lambda)
            .map(|_| {
                let z: Vec<f64> = (0..self.n).map(|_| self.rng.normal()).collect();
                let mut y = vec![0.0; self.n];
                for i in 0..self.n {
                    y[i] = (0..self.n).map(|k| self.b[i][k] * self.d[k] * z[k]).sum();
                }
                (0..self.n)
                    .map(|i| self.mean[i] + self.sigma * y[i])
                    .collect()
            })
            .collect();
        self.last_candidates = cands.clone();
        cands
    }

    /// Обновить распределение по значениям цели (меньше — лучше).
    #[allow(clippy::needless_range_loop)]
    pub fn tell(&mut self, f: &[f64]) {
        assert_eq!(f.len(), self.lambda, "cmaes: неверная длина f");
        assert_eq!(
            self.last_candidates.len(),
            self.lambda,
            "cmaes: tell без ask"
        );
        let mut order: Vec<usize> = (0..self.lambda).collect();
        order.sort_unstable_by(|&a, &b| {
            f[a].partial_cmp(&f[b]).unwrap_or(std::cmp::Ordering::Equal)
        });
        let old = self.mean.clone();
        let ys: Vec<Vec<f64>> = order
            .iter()
            .take(self.mu)
            .map(|&idx| {
                (0..self.n)
                    .map(|i| (self.last_candidates[idx][i] - old[i]) / self.sigma)
                    .collect()
            })
            .collect();
        let mut xmean = vec![0.0; self.n];
        for (i, y) in ys.iter().enumerate() {
            for k in 0..self.n {
                xmean[k] += self.weights[i] * y[k];
            }
        }
        for (k, m) in xmean.iter_mut().enumerate() {
            *m = old[k] + self.sigma * *m;
        }
        self.mean = xmean;
        let ymean: Vec<f64> = (0..self.n)
            .map(|i| (self.mean[i] - old[i]) / self.sigma)
            .collect();
        let inv_y = self.inv_sqrt_times(&ymean);
        let cs_factor = (self.cs * (2.0 - self.cs) * self.mueff).sqrt();
        for i in 0..self.n {
            self.ps[i] = (1.0 - self.cs) * self.ps[i] + cs_factor * inv_y[i];
        }
        let ps_norm = norm(&self.ps);
        let gen = self.generation as f64 + 1.0;
        let hsig = ps_norm / (1.0 - (1.0 - self.cs).powf(2.0 * gen)).sqrt()
            < (1.4 + 2.0 / (self.n as f64 + 1.0)) * self.chi_n;
        let pc_factor = (self.cc * (2.0 - self.cc) * self.mueff).sqrt();
        for i in 0..self.n {
            self.pc[i] = (1.0 - self.cc) * self.pc[i] + pc_factor * ymean[i];
        }
        self.sigma *= (self.cs / self.damps * (ps_norm / self.chi_n - 1.0)).exp();
        self.update_cov(&ys, hsig);
        self.decompose();
        self.generation += 1;
        self.last_candidates.clear();
    }

    #[allow(clippy::needless_range_loop)]
    fn update_cov(&mut self, ys: &[Vec<f64>], hsig: bool) {
        let n = self.n;
        let mut cov = vec![vec![0.0; n]; n];
        let base = 1.0 - self.c1 - self.cmu;
        let hfix = if hsig {
            0.0
        } else {
            self.c1 * self.cc * (2.0 - self.cc)
        };
        for i in 0..n {
            for j in 0..n {
                let mut v = base * self.cov[i][j];
                v += self.c1 * (self.pc[i] * self.pc[j] + hfix * self.cov[i][j]);
                for (k, y) in ys.iter().enumerate() {
                    v += self.cmu * self.weights[k] * y[i] * y[j];
                }
                cov[i][j] = v;
            }
        }
        self.cov = cov;
    }

    fn decompose(&mut self) {
        let (mut d, b) = eigen::jacobi(&self.cov).expect("cmaes: якоби");
        for v in &mut d {
            if !v.is_finite() || *v < 1e-20 {
                *v = 1e-20;
            }
        }
        self.b = b;
        self.d = d.into_iter().map(f64::sqrt).collect();
    }

    #[allow(clippy::needless_range_loop)]
    fn inv_sqrt_times(&self, y: &[f64]) -> Vec<f64> {
        let n = self.n;
        let z: Vec<f64> = (0..n)
            .map(|k| (0..n).map(|i| self.b[i][k] * y[i]).sum::<f64>() / self.d[k])
            .collect();
        (0..n)
            .map(|i| (0..n).map(|k| self.b[i][k] * z[k]).sum())
            .collect()
    }
}

fn weights(mu: usize) -> Vec<f64> {
    let raw: Vec<f64> = (0..mu)
        .map(|i| ((mu as f64 + 0.5).ln() - ((i + 1) as f64).ln()).max(0.0))
        .collect();
    let sum: f64 = raw.iter().sum();
    raw.into_iter().map(|w| w / sum).collect()
}

pub fn identity(n: usize) -> Vec<Vec<f64>> {
    let mut m = vec![vec![0.0; n]; n];
    for (i, row) in m.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    m
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|x| x * x).sum::<f64>().sqrt()
}

/// Клиппинг кандидата в единичный куб.
pub fn clip_unit(x: &[f64]) -> Vec<f64> {
    x.iter().map(|v| v.clamp(0.0, 1.0)).collect()
}

/// Квадратичный штраф за выход за границы: `weight * sum((raw - clipped)^2)`.
pub fn bound_penalty(raw: &[f64], clipped: &[f64], weight: f64) -> f64 {
    raw.iter()
        .zip(clipped)
        .map(|(r, c)| (r - c) * (r - c))
        .sum::<f64>()
        * weight
}
