use super::*;

#[test]
fn normalize_to_pixel_maps_endpoints_and_midpoint() {
    assert_eq!(normalize_to_pixel(0, -1920, 1920), -1920);
    assert_eq!(normalize_to_pixel(65535, -1920, 1920), -1);
    assert_eq!(normalize_to_pixel(0, 0, 2560), 0);
    assert_eq!(normalize_to_pixel(65535, 0, 2560), 2559);
    assert_eq!(normalize_to_pixel(32768, 0, 2560), 1280);
    assert_eq!(normalize_to_pixel(12345, 100, 1), 100);
    assert_eq!(normalize_to_pixel(12345, 100, 0), 100);
}

#[test]
fn pixel_to_normalized_clamps_and_round_trips() {
    assert_eq!(pixel_to_normalized(-3000, -1920, 1920), 0);
    assert_eq!(pixel_to_normalized(-1, -1920, 1920), 65535);
    assert_eq!(pixel_to_normalized(0, 0, 2560), 0);
    assert_eq!(pixel_to_normalized(2559, 0, 2560), 65535);
    assert_eq!(pixel_to_normalized(9999, 0, 2560), 65535);
    assert_eq!(pixel_to_normalized(50, 100, 1), 0);
    for pixel in [0, 1, 2, 1279, 1280, 2558, 2559] {
        let norm = pixel_to_normalized(pixel, 0, 2560);
        let back = normalize_to_pixel(norm, 0, 2560);
        assert!(
            (back - pixel).abs() <= 1,
            "pixel {pixel} -> {norm} -> {back}"
        );
    }
}

#[test]
fn mouse_button_flags_cover_all_buttons() {
    assert_eq!(button_flags(MouseButton::Left, true), MOUSEEVENTF_LEFTDOWN);
    assert_eq!(button_flags(MouseButton::Left, false), MOUSEEVENTF_LEFTUP);
    assert_eq!(
        button_flags(MouseButton::Right, true),
        MOUSEEVENTF_RIGHTDOWN
    );
    assert_eq!(button_flags(MouseButton::Right, false), MOUSEEVENTF_RIGHTUP);
    assert_eq!(
        button_flags(MouseButton::Middle, true),
        MOUSEEVENTF_MIDDLEDOWN
    );
    assert_eq!(
        button_flags(MouseButton::Middle, false),
        MOUSEEVENTF_MIDDLEUP
    );
}

#[test]
fn empty_text_and_zero_wheel_are_noops() {
    assert_eq!(inject_unicode_text(""), Ok(()));
    assert_eq!(send_wheel(0, 0), Ok(()));
    assert!(inject_unicode_text("").is_ok());
}
