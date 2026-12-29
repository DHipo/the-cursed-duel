use combat_core::*;

// --- Stage 1.2 Deterministic Combat Tests ---

#[test]
fn input_buffer_captures_press_and_consumes_once() {
    let mut buf = InputBuffer::new();
    buf.push(
        10,
        PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    );
    assert!(buf.has_unconsumed_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
    assert_eq!(
        buf.consume_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None),
        Some(RelDir::Neutral)
    );
    assert!(!buf.has_unconsumed_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
    assert_eq!(
        buf.consume_press(12, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None),
        None
    );
}

#[test]
fn input_buffer_survives_hitstop_freeze() {
    let mut buf = InputBuffer::new();
    buf.push(
        10,
        PlayerInputFrame {
            light_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    );
    for t in 11..=25 {
        buf.push(t, PlayerInputFrame::NEUTRAL);
        buf.freeze_age_for_hitstop();
    }
    assert!(buf.has_unconsumed_press(26, COMBO_BUFFER_WINDOW, ButtonMask::LIGHT, None));
}
