//! Собственное разложение симметричной матрицы методом Якоби (`REQ-M8-001`).

/// Максимум вращений: одно на пару за проход.
const MAX_SWEEPS: usize = 100;
/// Порог недиагональных элементов относительно масштаба матрицы.
const REL_TOL: f64 = 1e-15;

/// Собственные числа `d` и ортонормированные векторы `b` (по столбцам): `A = B D B^T`.
pub fn jacobi(a: &[Vec<f64>]) -> Result<(Vec<f64>, Vec<Vec<f64>>), String> {
    let n = a.len();
    if a.iter().any(|row| row.len() != n) {
        return Err("jacobi: матрица не квадратная".into());
    }
    if n > 40 {
        return Err(format!("jacobi: n = {n} > 40"));
    }
    let mut m = a.to_vec();
    let mut b = identity(n);
    for _ in 0..MAX_SWEEPS {
        let scale = m
            .iter()
            .enumerate()
            .map(|(i, row)| row[i].abs())
            .fold(1.0f64, f64::max);
        let off = max_off(&m);
        if off <= REL_TOL * scale {
            break;
        }
        for p in 0..n {
            for q in (p + 1)..n {
                if m[p][q].abs() <= REL_TOL * scale {
                    continue;
                }
                rotate(&mut m, &mut b, p, q);
            }
        }
    }
    let d = (0..n).map(|i| m[i][i]).collect();
    Ok((d, b))
}

fn identity(n: usize) -> Vec<Vec<f64>> {
    let mut b = vec![vec![0.0; n]; n];
    for (i, row) in b.iter_mut().enumerate() {
        row[i] = 1.0;
    }
    b
}

#[allow(clippy::needless_range_loop)]
fn max_off(m: &[Vec<f64>]) -> f64 {
    let mut off = 0.0f64;
    for (i, row) in m.iter().enumerate() {
        for j in (i + 1)..m.len() {
            off = off.max(row[j].abs());
        }
    }
    off
}

#[allow(clippy::needless_range_loop)]
fn rotate(m: &mut [Vec<f64>], b: &mut [Vec<f64>], p: usize, q: usize) {
    let apq = m[p][q];
    let theta = (m[q][q] - m[p][p]) / (2.0 * apq);
    let t = if theta >= 0.0 {
        1.0 / (theta + (theta * theta + 1.0).sqrt())
    } else {
        -1.0 / (-theta + (theta * theta + 1.0).sqrt())
    };
    let c = 1.0 / (t * t + 1.0).sqrt();
    let s = t * c;
    let (app, aqq) = (m[p][p], m[q][q]);
    for k in 0..m.len() {
        if k != p && k != q {
            let akp = m[k][p];
            let akq = m[k][q];
            m[k][p] = c * akp - s * akq;
            m[p][k] = m[k][p];
            m[k][q] = s * akp + c * akq;
            m[q][k] = m[k][q];
        }
    }
    m[p][p] = c * c * app - 2.0 * s * c * apq + s * s * aqq;
    m[q][q] = s * s * app + 2.0 * s * c * apq + c * c * aqq;
    m[p][q] = 0.0;
    m[q][p] = 0.0;
    for k in 0..b.len() {
        let (bp, bq) = (b[k][p], b[k][q]);
        b[k][p] = c * bp - s * bq;
        b[k][q] = s * bp + c * bq;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::needless_range_loop)]
    fn reconstruct(d: &[f64], b: &[Vec<f64>]) -> Vec<Vec<f64>> {
        let n = d.len();
        let mut a = vec![vec![0.0; n]; n];
        for i in 0..n {
            for j in 0..n {
                a[i][j] = (0..n).map(|k| b[i][k] * d[k] * b[j][k]).sum();
            }
        }
        a
    }

    #[test]
    #[allow(clippy::needless_range_loop)]
    fn random_symmetric_6x6_reconstruction() {
        let mut x = 0x1234_5678_9abc_def0u64;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 7;
            x ^= x << 17;
            (x >> 11) as f64 / (1u64 << 53) as f64 - 0.5
        };
        let n = 6;
        let mut a = vec![vec![0.0; n]; n];
        for i in 0..n {
            a[i][i] = next() * 4.0;
            for j in (i + 1)..n {
                let v = next() * 2.0;
                a[i][j] = v;
                a[j][i] = v;
            }
        }
        let (d, b) = jacobi(&a).unwrap();
        let r = reconstruct(&d, &b);
        for i in 0..n {
            for j in 0..n {
                assert!((r[i][j] - a[i][j]).abs() < 1e-9, "{i},{j}");
            }
        }
        for i in 0..n {
            for j in 0..n {
                let dot: f64 = (0..n).map(|k| b[k][i] * b[k][j]).sum();
                let want = if i == j { 1.0 } else { 0.0 };
                assert!((dot - want).abs() < 1e-9);
            }
        }
    }
}
