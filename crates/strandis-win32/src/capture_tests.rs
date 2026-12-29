use super::*;

#[test]
fn even_capture_size_rejects_empty_rects() {
    let zero = Rect {
        left: 0,
        top: 0,
        right: 0,
        bottom: 0,
    };
    assert!(matches!(
        even_capture_size(zero),
        Err(CaptureError::InvalidSize { .. })
    ));
    let one_pixel = Rect {
        left: 0,
        top: 0,
        right: 1,
        bottom: 10,
    };
    assert!(matches!(
        even_capture_size(one_pixel),
        Err(CaptureError::InvalidSize { .. })
    ));
}

#[test]
fn even_capture_size_truncates_odd_dimensions() {
    let rect = Rect {
        left: -100,
        top: 20,
        right: 1821,
        bottom: 1001,
    };
    assert_eq!(even_capture_size(rect), Ok((1920, 980)));
}
