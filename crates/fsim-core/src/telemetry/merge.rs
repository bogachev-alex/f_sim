//! Поэлементное сложение полей телеметрии (`REQ-M7-001`).

pub(super) fn add1<const N: usize>(a: &mut [u32; N], b: &[u32; N]) {
    for (x, y) in a.iter_mut().zip(b) {
        *x = x.saturating_add(*y);
    }
}

pub(super) fn add1f<const N: usize>(a: &mut [f32; N], b: &[f32; N]) {
    for (x, y) in a.iter_mut().zip(b) {
        *x += *y;
    }
}

pub(super) fn add2<const M: usize, const N: usize>(a: &mut [[u32; N]; M], b: &[[u32; N]; M]) {
    for (x, y) in a.iter_mut().zip(b) {
        add1(x, y);
    }
}

pub(super) fn add2f<const M: usize, const N: usize>(a: &mut [[f32; N]; M], b: &[[f32; N]; M]) {
    for (x, y) in a.iter_mut().zip(b) {
        add1f(x, y);
    }
}
