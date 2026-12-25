//! Small pictures for the "Add window or screen" picker (CAP-1).
//!
//! The picture rules are pure and tested here. Taking the picture from Windows sits in
//! `windows_thumbnailer.rs` behind the [`Thumbnailer`] trait.

use sp_core::UserError;

use crate::source::SourceId;

/// One finished picture, ready to show.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    /// Width in pixels.
    pub width: u32,
    /// Height in pixels.
    pub height: u32,
    /// The picture as PNG bytes.
    pub png: Vec<u8>,
}

/// Takes a small picture of a screen or window.
pub trait Thumbnailer {
    /// A picture no bigger than `max_width` by `max_height`, keeping its shape.
    ///
    /// # Errors
    /// Returns a plain-language [`UserError`] if the source is gone, minimised, or cannot
    /// be captured. The picker then shows a placeholder.
    fn thumbnail(
        &self,
        id: &SourceId,
        max_width: u32,
        max_height: u32,
    ) -> Result<Thumbnail, UserError>;
}

/// The error the picker shows a placeholder for.
#[must_use]
pub fn no_picture() -> UserError {
    UserError::new(
        "thumbnail_unavailable",
        "No preview is available for this one.",
        "You can still add it. The preview appears once it is showing.",
    )
}

/// The size to shrink to: fits inside the box, keeps the shape, never enlarges, and is
/// at least 1 pixel each way.
#[must_use]
pub(crate) fn fit(width: u32, height: u32, max_width: u32, max_height: u32) -> (u32, u32) {
    if width == 0 || height == 0 || max_width == 0 || max_height == 0 {
        return (0, 0);
    }
    if width <= max_width && height <= max_height {
        return (width, height);
    }
    // Compare ratios with integers: width/max_width against height/max_height.
    let wide = u64::from(width) * u64::from(max_height) > u64::from(height) * u64::from(max_width);
    let (w, h) = if wide {
        let h = u64::from(height) * u64::from(max_width) / u64::from(width);
        (u64::from(max_width), h)
    } else {
        let w = u64::from(width) * u64::from(max_height) / u64::from(height);
        (w, u64::from(max_height))
    };
    (
        u32::try_from(w.max(1)).unwrap_or(1),
        u32::try_from(h.max(1)).unwrap_or(1),
    )
}

/// Shrink a BGRA picture by averaging the source pixels under each new pixel. Returns
/// `None` if the buffer does not match the stated size or a size is zero.
#[must_use]
pub(crate) fn shrink_bgra(
    source: &[u8],
    width: u32,
    height: u32,
    target_width: u32,
    target_height: u32,
) -> Option<Vec<u8>> {
    let (w, h) = (usize::try_from(width).ok()?, usize::try_from(height).ok()?);
    let (tw, th) = (
        usize::try_from(target_width).ok()?,
        usize::try_from(target_height).ok()?,
    );
    if w == 0 || h == 0 || tw == 0 || th == 0 || tw > w || th > h {
        return None;
    }
    if source.len() != w.checked_mul(h)?.checked_mul(4)? {
        return None;
    }
    let mut out = Vec::with_capacity(tw * th * 4);
    for ty in 0..th {
        let (y0, y1) = (ty * h / th, ((ty + 1) * h / th).max(ty * h / th + 1));
        for tx in 0..tw {
            let (x0, x1) = (tx * w / tw, ((tx + 1) * w / tw).max(tx * w / tw + 1));
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for y in y0..y1 {
                let row = source.get((y * w + x0) * 4..(y * w + x1) * 4)?;
                for pixel in row.chunks_exact(4) {
                    for (total, &channel) in sum.iter_mut().zip(pixel) {
                        *total += u32::from(channel);
                    }
                    count += 1;
                }
            }
            let count = count.max(1);
            for total in sum {
                out.push(u8::try_from(total / count).unwrap_or(u8::MAX));
            }
        }
    }
    Some(out)
}

/// Encode a BGRA picture as an opaque PNG. Window captures often carry a zero alpha,
/// so the alpha channel is dropped rather than shown as see-through.
///
/// # Errors
/// Returns the "no preview" error if the buffer does not match the size.
pub(crate) fn encode_png(width: u32, height: u32, bgra: &[u8]) -> Result<Vec<u8>, UserError> {
    let expected = usize::try_from(width)
        .ok()
        .zip(usize::try_from(height).ok())
        .and_then(|(w, h)| w.checked_mul(h)?.checked_mul(4));
    if width == 0 || height == 0 || expected != Some(bgra.len()) {
        return Err(no_picture());
    }
    let rgb: Vec<u8> = bgra
        .chunks_exact(4)
        .flat_map(|p| {
            [p.get(2), p.get(1), p.first()]
                .into_iter()
                .flatten()
                .copied()
        })
        .collect();
    let mut bytes = Vec::new();
    let mut encoder = png::Encoder::new(&mut bytes, width, height);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|_| no_picture())?;
    writer.write_image_data(&rgb).map_err(|_| no_picture())?;
    writer.finish().map_err(|_| no_picture())?;
    Ok(bytes)
}

/// Shrink and encode one captured frame into a [`Thumbnail`].
///
/// # Errors
/// Returns the "no preview" error for an empty or mismatched frame.
pub(crate) fn make_thumbnail(
    bgra: &[u8],
    width: u32,
    height: u32,
    max_width: u32,
    max_height: u32,
) -> Result<Thumbnail, UserError> {
    let (tw, th) = fit(width, height, max_width, max_height);
    let small = shrink_bgra(bgra, width, height, tw, th).ok_or_else(no_picture)?;
    Ok(Thumbnail {
        width: tw,
        height: th,
        png: encode_png(tw, th, &small)?,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cap_1_fit_keeps_the_shape_and_never_enlarges() {
        assert_eq!(fit(1920, 1080, 320, 180), (320, 180));
        assert_eq!(fit(1080, 1920, 320, 180), (101, 180));
        assert_eq!(fit(100, 50, 320, 180), (100, 50));
        assert_eq!(fit(4000, 10, 320, 180), (320, 1));
        assert_eq!(fit(0, 10, 320, 180), (0, 0));
    }

    #[test]
    fn cap_1_shrink_averages_the_pixels_under_each_new_pixel() {
        // 2x1 picture: one black pixel and one white pixel, shrunk to 1x1 = grey.
        let source = [0, 0, 0, 255, 255, 255, 255, 255];
        let small = shrink_bgra(&source, 2, 1, 1, 1);
        assert_eq!(small, Some(vec![127, 127, 127, 255]));
    }

    #[test]
    fn cap_1_shrink_refuses_a_buffer_that_does_not_match_its_size() {
        assert_eq!(shrink_bgra(&[0; 7], 2, 1, 1, 1), None);
        assert_eq!(shrink_bgra(&[0; 8], 2, 1, 0, 1), None);
        assert_eq!(shrink_bgra(&[0; 8], 2, 1, 4, 1), None);
    }

    #[test]
    fn cap_1_a_thumbnail_is_a_real_png_with_the_fitted_size() {
        let (w, h) = (640u32, 360u32);
        let frame = vec![200u8; (w * h * 4) as usize];
        let thumb = make_thumbnail(&frame, w, h, 320, 180);
        let Ok(thumb) = thumb else {
            panic!("thumbnail failed");
        };
        assert_eq!((thumb.width, thumb.height), (320, 180));
        assert_eq!(
            thumb.png.get(..8),
            Some(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A][..])
        );
    }

    #[test]
    fn cap_1_png_swaps_blue_and_red_and_ignores_alpha() {
        // One BGRA pixel: blue 10, green 20, red 30, alpha 0.
        let bytes = encode_png(1, 1, &[10, 20, 30, 0]);
        let Ok(bytes) = bytes else {
            panic!("encode failed");
        };
        let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        let Ok(mut reader) = decoder.read_info() else {
            panic!("not a png");
        };
        let mut pixels = vec![0u8; reader.output_buffer_size().unwrap_or(0)];
        assert!(reader.next_frame(&mut pixels).is_ok());
        assert_eq!(pixels.get(..3), Some(&[30, 20, 10][..]));
    }

    #[test]
    fn cap_1_an_empty_or_wrong_sized_frame_has_no_preview_not_a_crash() {
        assert!(make_thumbnail(&[], 0, 0, 320, 180).is_err());
        assert!(make_thumbnail(&[0; 10], 4, 4, 320, 180).is_err());
        assert_eq!(
            encode_png(2, 2, &[0; 3]).err().map(|e| e.code),
            Some("thumbnail_unavailable")
        );
    }
}
