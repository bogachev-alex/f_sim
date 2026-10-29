use fsim_wasm::{Engine, FrameLayout};

/// Отладочный блок: намерения (4), решение (3), 4 кандидата по 6, 2 команды по 3 рывка по 4.
const DEBUG_FIELDS: u32 = 4 + 3 + 4 * 6 + 2 * 3 * 4;

#[test]
fn layout_offsets_are_consistent() {
    let l = FrameLayout::new();
    let off = l.debug_offset.expect("смещение отладки");
    let fields = l.debug_fields.expect("размер отладки");
    assert_eq!(fields, DEBUG_FIELDS);
    assert_eq!(l.stride, off + fields);
    assert_eq!(off, l.ball_offset + l.ball_fields);
}

#[test]
fn live_match_emits_decisions_in_debug_block() {
    let l = FrameLayout::new();
    let off = l.debug_offset.expect("смещение отладки") as usize;
    let mut e = Engine::live(3, 0.62, "", "", "", "").expect("матч создаётся");
    let frames = e.run_to(800);
    assert!(!frames.is_empty());
    assert_eq!(frames.len() % l.stride as usize, 0);
    let mut decisions = 0;
    for f in frames.chunks(l.stride as usize) {
        assert!(f.iter().all(|v| v.is_finite()), "отладка без NaN");
        if f[off + 4] >= 0.0 {
            decisions += 1;
        }
    }
    assert!(decisions > 0, "в отладке есть тик решения");
}
