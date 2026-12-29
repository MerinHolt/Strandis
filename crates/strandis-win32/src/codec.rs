//! JPEG encoding for captured BGRA frames using `jpeg-encoder`.

use crate::error::CaptureError;
use jpeg_encoder::{ColorType, Encoder};

/// Validated JPEG quality in the supported 40..=85 range.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EncodeQuality(u8);

impl EncodeQuality {
    pub const MIN: u8 = 40;
    pub const MAX: u8 = 85;
    /// Default streaming quality for Strandis v1.
    pub const DEFAULT: u8 = 55;
    /// Higher-quality alternative measured by the benchmark.
    pub const HIGH: u8 = 75;

    pub fn new(value: u8) -> Result<Self, CaptureError> {
        if (Self::MIN..=Self::MAX).contains(&value) {
            Ok(Self(value))
        } else {
            Err(CaptureError::InvalidQuality(value))
        }
    }

    pub fn value(self) -> u8 {
        self.0
    }
}

/// Result of one JPEG encode.
#[derive(Debug, Clone)]
pub struct EncodedJpeg {
    pub bytes: Vec<u8>,
    /// Dimensions actually encoded (even-truncated from the input).
    pub width: u32,
    pub height: u32,
}

/// Truncate capture dimensions down to even values.
pub fn even_dimensions(width: u32, height: u32) -> (u32, u32) {
    (width & !1, height & !1)
}

/// Encode a top-down BGRA frame (`width * height * 4` bytes, no row padding)
/// into a JPEG. Odd dimensions are cropped down to even values by copying the
/// retained rows; even dimensions are encoded straight from the input slice.
pub fn encode_bgra_to_jpeg(
    bgra: &[u8],
    width: u32,
    height: u32,
    quality: EncodeQuality,
) -> Result<EncodedJpeg, CaptureError> {
    let (even_width, even_height) = even_dimensions(width, height);
    if even_width == 0 || even_height == 0 {
        return Err(CaptureError::InvalidSize { width, height });
    }
    if even_width > u16::MAX as u32 || even_height > u16::MAX as u32 {
        return Err(CaptureError::InvalidSize {
            width: even_width,
            height: even_height,
        });
    }
    let stride = width as usize * 4;
    let expected = stride * height as usize;
    if bgra.len() < expected {
        return Err(CaptureError::BufferTooSmall {
            expected,
            actual: bgra.len(),
        });
    }

    let cropped;
    let data: &[u8] = if even_width == width && even_height == height {
        bgra
    } else {
        let row_bytes = even_width as usize * 4;
        let mut buffer = Vec::with_capacity(row_bytes * even_height as usize);
        for row in 0..even_height as usize {
            let start = row * stride;
            buffer.extend_from_slice(&bgra[start..start + row_bytes]);
        }
        cropped = buffer;
        &cropped
    };

    let mut bytes = Vec::new();
    Encoder::new(&mut bytes, quality.value())
        .encode(data, even_width as u16, even_height as u16, ColorType::Bgra)
        .map_err(|error| CaptureError::Encode(error.to_string()))?;
    Ok(EncodedJpeg {
        bytes,
        width: even_width,
        height: even_height,
    })
}

/// Structural check: SOI at the start and EOI at the end.
pub fn looks_like_jpeg(bytes: &[u8]) -> bool {
    bytes.len() >= 4
        && bytes[0] == 0xFF
        && bytes[1] == 0xD8
        && bytes[bytes.len() - 2] == 0xFF
        && bytes[bytes.len() - 1] == 0xD9
}

/// Walk JPEG segments and return `(width, height)` from the first SOF marker.
/// Used to verify encoder output without writing frames to disk.
pub fn parse_sof_dimensions(bytes: &[u8]) -> Option<(u16, u16)> {
    if bytes.len() < 4 || bytes[0] != 0xFF || bytes[1] != 0xD8 {
        return None;
    }
    let mut index = 2usize;
    while index + 1 < bytes.len() {
        if bytes[index] != 0xFF {
            return None;
        }
        let mut marker_pos = index + 1;
        while marker_pos < bytes.len() && bytes[marker_pos] == 0xFF {
            marker_pos += 1;
        }
        if marker_pos >= bytes.len() {
            return None;
        }
        let marker = bytes[marker_pos];
        index = marker_pos + 1;
        if marker == 0xD9 || marker == 0xDA {
            return None;
        }
        if marker == 0x01 || (0xD0..=0xD7).contains(&marker) {
            continue;
        }
        if index + 2 > bytes.len() {
            return None;
        }
        let segment_len = u16::from_be_bytes([bytes[index], bytes[index + 1]]) as usize;
        if segment_len < 2 || index + segment_len > bytes.len() {
            return None;
        }
        if matches!(marker, 0xC0..=0xC3) {
            if segment_len < 7 {
                return None;
            }
            let height = u16::from_be_bytes([bytes[index + 3], bytes[index + 4]]);
            let width = u16::from_be_bytes([bytes[index + 5], bytes[index + 6]]);
            return Some((width, height));
        }
        index += segment_len;
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gradient_bgra(width: u32, height: u32) -> Vec<u8> {
        let mut pixels = Vec::with_capacity(width as usize * height as usize * 4);
        for y in 0..height {
            for x in 0..width {
                pixels.push((x % 256) as u8);
                pixels.push((y % 256) as u8);
                pixels.push(((x + y) % 256) as u8);
                pixels.push(255);
            }
        }
        pixels
    }

    #[test]
    fn quality_range_is_enforced() {
        assert!(EncodeQuality::new(39).is_err());
        assert!(EncodeQuality::new(40).is_ok());
        assert!(EncodeQuality::new(85).is_ok());
        assert!(EncodeQuality::new(86).is_err());
        assert_eq!(EncodeQuality::new(55).unwrap().value(), 55);
    }

    #[test]
    fn encodes_even_frame_with_valid_markers() {
        let pixels = gradient_bgra(64, 48);
        let quality = EncodeQuality::new(EncodeQuality::DEFAULT).unwrap();
        let encoded = encode_bgra_to_jpeg(&pixels, 64, 48, quality).unwrap();
        assert_eq!(encoded.width, 64);
        assert_eq!(encoded.height, 48);
        assert!(looks_like_jpeg(&encoded.bytes));
        assert_eq!(parse_sof_dimensions(&encoded.bytes), Some((64, 48)));
        assert!(encoded.bytes.len() > 100);
    }

    #[test]
    fn crops_odd_frame_to_even_dimensions() {
        let pixels = gradient_bgra(65, 49);
        let quality = EncodeQuality::new(EncodeQuality::HIGH).unwrap();
        let encoded = encode_bgra_to_jpeg(&pixels, 65, 49, quality).unwrap();
        assert_eq!((encoded.width, encoded.height), (64, 48));
        assert!(looks_like_jpeg(&encoded.bytes));
        assert_eq!(parse_sof_dimensions(&encoded.bytes), Some((64, 48)));
    }

    #[test]
    fn rejects_short_buffer_and_degenerate_size() {
        let quality = EncodeQuality::new(EncodeQuality::HIGH).unwrap();
        let short = vec![0u8; 10];
        assert!(matches!(
            encode_bgra_to_jpeg(&short, 64, 48, quality),
            Err(CaptureError::BufferTooSmall { .. })
        ));
        assert!(matches!(
            encode_bgra_to_jpeg(&short, 1, 1, quality),
            Err(CaptureError::InvalidSize { .. })
        ));
    }
}
