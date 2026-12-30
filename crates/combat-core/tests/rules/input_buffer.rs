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

#[test]
fn input_buffer_consumes_newest_press_first() {
    let mut buf = InputBuffer::new();
    for tick in 0..INPUT_BUFFER_CAPACITY as u32 {
        buf.push(tick, PlayerInputFrame::NEUTRAL);
    }
    buf.push(
        20,
        PlayerInputFrame {
            movement: LockOnMoveInput {
                forward: 1.0,
                strafe: 0.0,
            },
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    );
    buf.push(
        22,
        PlayerInputFrame {
            movement: LockOnMoveInput {
                forward: -1.0,
                strafe: 0.0,
            },
            heavy_just_pressed: true,
            ..PlayerInputFrame::NEUTRAL
        },
    );
    buf.push(23, PlayerInputFrame::NEUTRAL);

    assert_eq!(
        buf.consume_press(23, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None),
        Some(RelDir::Away)
    );
    assert_eq!(
        buf.consume_press(23, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None),
        Some(RelDir::Toward)
    );
    assert_eq!(
        buf.consume_press(23, COMBO_BUFFER_WINDOW, ButtonMask::HEAVY, None),
        None
    );
}
