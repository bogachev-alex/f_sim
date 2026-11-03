//! Венгерский алгоритм не зависает на нефинитных и огромных стоимостях (`REQ-M8-002`):
//! якорь удалённого игрока даёт `-f32::MAX`, время прибытия переполняется в `inf`.

use fsim_core::defense::hungarian::{solve, total, CostMatrix, COST_CAP, MAX_ROWS};

fn is_valid(c: &CostMatrix, out: &[usize; MAX_ROWS]) -> bool {
    let mut used = [false; 20];
    for &j in out.iter().take(c.n) {
        if j >= c.m || used[j] {
            return false;
        }
        used[j] = true;
    }
    true
}

#[test]
fn infinite_and_nan_costs_terminate_with_a_valid_assignment() {
    for bad in [
        f32::INFINITY,
        f32::NEG_INFINITY,
        f32::NAN,
        f32::MAX,
        f32::MIN,
    ] {
        let mut c = CostMatrix::new(4, 6);
        for i in 0..4 {
            for j in 0..6 {
                c.set(i, j, (i + j) as f32);
            }
        }
        c.set(0, 0, bad);
        c.set(2, 3, bad);
        let mut out = [0usize; MAX_ROWS];
        solve(&c, &mut out);
        assert!(is_valid(&c, &out), "{bad}: неверное назначение {out:?}");
    }
}

#[test]
fn an_all_infinite_column_is_never_preferred_over_finite_ones() {
    let mut c = CostMatrix::new(3, 5);
    for i in 0..3 {
        for j in 0..5 {
            c.set(i, j, 1.0 + (i * 5 + j) as f32 * 0.1);
        }
        c.set(i, 0, f32::INFINITY);
    }
    let mut out = [0usize; MAX_ROWS];
    solve(&c, &mut out);
    assert!(is_valid(&c, &out));
    assert!(out.iter().take(3).all(|&j| j != 0), "{out:?}");
    assert!(total(&c, &out) < COST_CAP as f64);
}

#[test]
fn all_rows_forced_onto_capped_columns_still_terminates() {
    let mut c = CostMatrix::new(3, 3);
    for i in 0..3 {
        for j in 0..3 {
            c.set(i, j, f32::INFINITY);
        }
    }
    let mut out = [0usize; MAX_ROWS];
    solve(&c, &mut out);
    assert!(is_valid(&c, &out));
}

#[test]
fn finite_costs_are_unchanged() {
    let mut c = CostMatrix::new(2, 3);
    let v = [[4.0, 1.0, 3.0], [2.0, 0.0, 5.0]];
    for (i, row) in v.iter().enumerate() {
        for (j, &x) in row.iter().enumerate() {
            c.set(i, j, x);
        }
    }
    assert_eq!(c.get(1, 2), 5.0);
    let mut out = [0usize; MAX_ROWS];
    solve(&c, &mut out);
    assert_eq!(total(&c, &out), 3.0);
}
