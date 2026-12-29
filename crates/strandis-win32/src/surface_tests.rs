use super::*;

#[test]
fn copy_packed_rows_honors_padded_row_pitch() {
    // 2x2 image, packed width 8 bytes, row pitch 12 bytes (4 padding bytes).
    let src: Vec<u8> = (0u8..24).collect();
    let mut dst = vec![0u8; 16];
    copy_packed_rows(&src, 12, &mut dst, 2, 2).unwrap();
    assert_eq!(&dst[0..8], &src[0..8]);
    assert_eq!(&dst[8..16], &src[12..20]);
}

#[test]
fn copy_packed_rows_crops_columns_wider_than_target() {
    // Texture is 4 px wide (16 bytes) but target crops to 2 px (8 bytes),
    // as happens when normalizing an odd monitor width to even.
    let src: Vec<u8> = (0u8..32).collect();
    let mut dst = vec![0u8; 16];
    copy_packed_rows(&src, 16, &mut dst, 2, 2).unwrap();
    assert_eq!(&dst[0..8], &src[0..8]);
    assert_eq!(&dst[8..16], &src[16..24]);
}

#[test]
fn copy_packed_rows_rejects_pitch_and_buffers() {
    let src = vec![0u8; 16];
    let mut dst = vec![0u8; 16];
    assert_eq!(
        copy_packed_rows(&src, 7, &mut dst, 2, 2),
        Err(CaptureError::InvalidPitch {
            row_pitch: 7,
            row_bytes: 8
        })
    );
    let mut tight = vec![0u8; 16];
    assert!(matches!(
        copy_packed_rows(&src[0..12], 8, &mut tight, 2, 2),
        Err(CaptureError::BufferTooSmall { .. })
    ));
    let mut small_dst = vec![0u8; 8];
    assert!(matches!(
        copy_packed_rows(&src, 8, &mut small_dst, 2, 2),
        Err(CaptureError::BufferTooSmall { .. })
    ));
    assert_eq!(
        copy_packed_rows(&src, 8, &mut dst, 0, 2),
        Err(CaptureError::InvalidSize {
            width: 0,
            height: 2
        })
    );
}

#[test]
fn copy_packed_rows_accepts_last_row_without_padding() {
    // Buffer ends exactly at the last packed row (no trailing padding).
    let src: Vec<u8> = (0u8..20).collect();
    let mut dst = vec![0u8; 16];
    copy_packed_rows(&src, 12, &mut dst, 2, 2).unwrap();
    assert_eq!(&dst[8..16], &src[12..20]);
}
