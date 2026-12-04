//! Small pure conversions from raw Windows numbers to our [`crate::Display`] fields.
//!
//! Kept separate from the Windows calls so they are tested without any hardware.

/// Windows reports scaling as DPI, where 96 is 100%. Returns a percentage such as
/// 100, 125 or 150. A DPI of 0 (unknown) is treated as 100%.
#[must_use]
pub(crate) fn scale_percent(dpi: u32) -> u32 {
    if dpi == 0 {
        return 100;
    }
    // u64 so a silly DPI value cannot overflow.
    u32::try_from(u64::from(dpi) * 100 / 96).unwrap_or(100)
}

/// Pixel size from a rectangle's edges. A broken rectangle (right before left) gives 0.
#[must_use]
pub(crate) fn size_from_edges(low: i32, high: i32) -> u32 {
    u32::try_from(i64::from(high) - i64::from(low)).unwrap_or(0)
}

/// Turn a fixed-size, zero-terminated UTF-16 buffer from Windows into a String.
#[must_use]
pub(crate) fn from_wide(buffer: &[u16]) -> String {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    String::from_utf16_lossy(buffer.get(..end).unwrap_or(&[]))
}

/// A name for the "Show on" list. Windows often returns an empty or generic text, so
/// fall back to something a person can read.
#[must_use]
pub(crate) fn friendly_name(raw: &str, is_primary: bool) -> String {
    let trimmed = raw.trim();
    let generic = trimmed.is_empty() || trimmed.eq_ignore_ascii_case("generic pnp monitor");
    match (generic, is_primary) {
        (false, _) => trimmed.to_owned(),
        (true, true) => "Main screen".to_owned(),
        (true, false) => "Extra screen".to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn out_2_scale_is_a_percentage_of_96_dpi() {
        assert_eq!(scale_percent(96), 100);
        assert_eq!(scale_percent(120), 125);
        assert_eq!(scale_percent(144), 150);
        assert_eq!(scale_percent(192), 200);
        assert_eq!(scale_percent(240), 250);
    }

    #[test]
    fn out_2_unknown_or_silly_dpi_never_panics() {
        assert_eq!(scale_percent(0), 100);
        assert!(scale_percent(u32::MAX) > 0);
    }

    #[test]
    fn out_2_size_handles_negative_origins_and_broken_rectangles() {
        assert_eq!(size_from_edges(0, 1920), 1920);
        assert_eq!(size_from_edges(-1920, 0), 1920);
        assert_eq!(size_from_edges(100, 50), 0);
        assert_eq!(size_from_edges(i32::MIN, i32::MAX), u32::MAX);
    }

    #[test]
    fn out_2_wide_text_stops_at_the_terminator() {
        let mut buffer = [0u16; 8];
        for (slot, c) in buffer.iter_mut().zip("Dell".encode_utf16()) {
            *slot = c;
        }
        assert_eq!(from_wide(&buffer), "Dell");
        assert_eq!(from_wide(&[]), "");
        let full: Vec<u16> = "abc".encode_utf16().collect();
        assert_eq!(from_wide(&full), "abc");
    }

    #[test]
    fn out_2_generic_names_become_readable() {
        assert_eq!(friendly_name("Generic PnP Monitor", true), "Main screen");
        assert_eq!(friendly_name("", false), "Extra screen");
        assert_eq!(friendly_name("  DELL U2720Q ", false), "DELL U2720Q");
    }
}
