//! Checks a file before it becomes an image item (PRD SL-1, SL-2; AGENTS.md section 7.2).
//!
//! Files are untrusted. This only reads a few header bytes and file metadata. It never
//! decodes the image. Decoding, when added, must run on bounded resources and have a
//! fuzz target.

use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};

use sp_core::UserError;

/// Largest image file accepted (100 MB). Bigger files are refused, not loaded.
pub const MAX_IMAGE_BYTES: u64 = 100 * 1024 * 1024;

/// File extensions accepted as pictures (lower case). The file picker uses the same list.
pub const IMAGE_EXTENSIONS: &[&str] = &["png", "jpg", "jpeg", "webp", "gif", "bmp"];

/// How many leading bytes are read to recognise the format.
const HEADER_BYTES: usize = 16;

/// Image formats supported in the MVP (PRD SL-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageKind {
    /// PNG.
    Png,
    /// JPEG (`.jpg` or `.jpeg`).
    Jpeg,
    /// WebP.
    Webp,
    /// GIF.
    Gif,
    /// BMP.
    Bmp,
}

/// A file that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImageInfo {
    /// The resolved path of the file.
    pub path: PathBuf,
    /// The file name, shown on the row.
    pub name: String,
    /// The detected format.
    pub kind: ImageKind,
}

/// Recognise an image format from the first bytes of a file. Returns `None` for
/// anything else.
#[must_use]
pub fn sniff(header: &[u8]) -> Option<ImageKind> {
    if header.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageKind::Png)
    } else if header.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageKind::Jpeg)
    } else if header.starts_with(b"GIF87a") || header.starts_with(b"GIF89a") {
        Some(ImageKind::Gif)
    } else if header.starts_with(b"BM") {
        Some(ImageKind::Bmp)
    } else if header.starts_with(b"RIFF") && header.get(8..12) == Some(b"WEBP".as_slice()) {
        Some(ImageKind::Webp)
    } else {
        None
    }
}

fn kind_for_extension(extension: &str) -> Option<ImageKind> {
    match extension.to_ascii_lowercase().as_str() {
        "png" => Some(ImageKind::Png),
        "jpg" | "jpeg" => Some(ImageKind::Jpeg),
        "webp" => Some(ImageKind::Webp),
        "gif" => Some(ImageKind::Gif),
        "bmp" => Some(ImageKind::Bmp),
        _ => None,
    }
}

/// Windows reserved device names, with or without an extension (`CON`, `nul.png`).
pub(crate) fn is_reserved_name(file_name: &str) -> bool {
    let stem = file_name.split('.').next().unwrap_or_default();
    let upper = stem.trim_end().to_ascii_uppercase();
    matches!(upper.as_str(), "CON" | "PRN" | "AUX" | "NUL")
        || ["COM", "LPT"].iter().any(|prefix| {
            upper
                .strip_prefix(prefix)
                .is_some_and(|rest| matches!(rest.as_bytes(), [b'1'..=b'9']))
        })
}

/// Windows device-namespace paths (`\\.\`, `\\?\`) can point at devices, not files.
pub(crate) fn is_device_path(path: &Path) -> bool {
    let text = path.to_string_lossy();
    text.starts_with(r"\\.\") || text.starts_with(r"\\?\") || text.starts_with("//./")
}

pub(crate) fn read_header(path: &Path) -> std::io::Result<Vec<u8>> {
    let mut header = Vec::with_capacity(HEADER_BYTES);
    File::open(path)?
        .take(HEADER_BYTES as u64)
        .read_to_end(&mut header)?;
    Ok(header)
}

pub(crate) fn cannot_use(name: &str, why: &str, fix: &str, code: &'static str) -> UserError {
    UserError::new(code, format!("We can't use \"{name}\". {why}"), fix)
}

/// Check that `path` is a real image file we support: a safe name, a supported
/// extension, a sensible size, and a header that matches the extension.
///
/// # Errors
/// Returns a plain-language [`UserError`] naming the file (never its folder) and what
/// to do next.
pub fn validate_image(path: &Path) -> Result<ImageInfo, UserError> {
    let name = path
        .file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default();
    if name.is_empty() || is_device_path(path) || is_reserved_name(&name) {
        return Err(cannot_use(
            &name,
            "That name isn't allowed.",
            "Rename the file, then add it again.",
            "file_name_not_allowed",
        ));
    }

    let expected = path
        .extension()
        .and_then(|e| e.to_str())
        .and_then(kind_for_extension)
        .ok_or_else(|| {
            cannot_use(
                &name,
                "This type of file isn't supported yet.",
                "Use a PNG, JPG, WEBP, GIF or BMP picture.",
                "image_unsupported",
            )
        })?;

    let metadata = fs::metadata(path).map_err(|_| {
        cannot_use(
            &name,
            "It may have been moved or deleted.",
            "Check that the file is still there, then add it again.",
            "file_missing",
        )
    })?;
    if !metadata.is_file() {
        return Err(cannot_use(
            &name,
            "It isn't a file.",
            "Pick a picture file.",
            "file_missing",
        ));
    }
    if metadata.len() == 0 {
        return Err(cannot_use(
            &name,
            "The file is empty.",
            "Pick a different picture.",
            "file_not_an_image",
        ));
    }
    if metadata.len() > MAX_IMAGE_BYTES {
        return Err(cannot_use(
            &name,
            "The file is too big.",
            "Use a picture under 100 MB.",
            "file_too_big",
        ));
    }

    let header = read_header(path).map_err(|_| {
        cannot_use(
            &name,
            "We couldn't open it.",
            "Close any program using it, then try again.",
            "file_unreadable",
        )
    })?;
    if sniff(&header) != Some(expected) {
        return Err(cannot_use(
            &name,
            "It doesn't look like a real picture of that type.",
            "Open it in another program and save it as a PNG or JPG.",
            "file_not_an_image",
        ));
    }

    let resolved = fs::canonicalize(path).map_err(|_| {
        cannot_use(
            &name,
            "We couldn't find where it is.",
            "Check that the file is still there, then add it again.",
            "file_missing",
        )
    })?;
    Ok(ImageInfo {
        path: resolved,
        name,
        kind: expected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;

    const PNG: &[u8] = &[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A, 0, 0, 0, 0];

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        let mut file = File::create(&path).expect("create test file");
        file.write_all(bytes).expect("write test file");
        path
    }

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp dir")
    }

    fn code(result: Result<ImageInfo, UserError>) -> Option<&'static str> {
        result.err().map(|e| e.code)
    }

    #[test]
    fn sl_2_sniff_recognises_every_supported_format() {
        assert_eq!(sniff(PNG), Some(ImageKind::Png));
        assert_eq!(sniff(&[0xFF, 0xD8, 0xFF, 0xE0]), Some(ImageKind::Jpeg));
        assert_eq!(sniff(b"GIF89a...."), Some(ImageKind::Gif));
        assert_eq!(sniff(b"GIF87a...."), Some(ImageKind::Gif));
        assert_eq!(sniff(b"BM......"), Some(ImageKind::Bmp));
        assert_eq!(sniff(b"RIFF\0\0\0\0WEBPVP8 "), Some(ImageKind::Webp));
    }

    #[test]
    fn sl_2_sniff_rejects_everything_else() {
        assert_eq!(sniff(b""), None);
        assert_eq!(sniff(b"MZ\x90\x00"), None);
        assert_eq!(sniff(b"%PDF-1.7"), None);
        assert_eq!(sniff(b"RIFF\0\0\0\0WAVEfmt "), None);
        assert_eq!(sniff(b"RIFF"), None);
    }

    #[test]
    fn sl_1_a_real_png_is_accepted_and_named() {
        let dir = temp();
        let path = write(dir.path(), "Logo.PNG", PNG);
        let info = validate_image(&path).expect("valid png");
        assert_eq!(info.name, "Logo.PNG");
        assert_eq!(info.kind, ImageKind::Png);
        assert!(info.path.is_absolute());
    }

    #[test]
    fn sl_2_jpg_and_jpeg_extensions_both_work() {
        let dir = temp();
        let jpeg = [0xFF, 0xD8, 0xFF, 0xE0, 0, 0];
        assert!(validate_image(&write(dir.path(), "a.jpg", &jpeg)).is_ok());
        assert!(validate_image(&write(dir.path(), "b.jpeg", &jpeg)).is_ok());
    }

    #[test]
    fn sl_2_unsupported_extension_is_refused() {
        let dir = temp();
        let path = write(dir.path(), "notes.txt", b"hello");
        assert_eq!(code(validate_image(&path)), Some("image_unsupported"));
        let path = write(dir.path(), "noext", PNG);
        assert_eq!(code(validate_image(&path)), Some("image_unsupported"));
    }

    #[test]
    fn sl_2_extension_must_match_the_content() {
        let dir = temp();
        // A program renamed to .png, and a PNG renamed to .jpg.
        let exe = write(dir.path(), "evil.png", b"MZ\x90\x00\x03\x00\x00\x00");
        assert_eq!(code(validate_image(&exe)), Some("file_not_an_image"));
        let wrong = write(dir.path(), "wrong.jpg", PNG);
        assert_eq!(code(validate_image(&wrong)), Some("file_not_an_image"));
    }

    #[test]
    fn sl_1_missing_file_and_folder_are_refused_politely() {
        let dir = temp();
        assert_eq!(
            code(validate_image(&dir.path().join("gone.png"))),
            Some("file_missing")
        );
        let folder = dir.path().join("pictures.png");
        fs::create_dir(&folder).expect("create folder");
        assert_eq!(code(validate_image(&folder)), Some("file_missing"));
    }

    #[test]
    fn sl_1_empty_file_is_refused() {
        let dir = temp();
        let path = write(dir.path(), "empty.png", b"");
        assert_eq!(code(validate_image(&path)), Some("file_not_an_image"));
    }

    #[test]
    fn sl_1_oversized_file_is_refused_without_reading_it() {
        let dir = temp();
        let path = write(dir.path(), "huge.png", PNG);
        File::options()
            .write(true)
            .open(&path)
            .expect("open")
            .set_len(MAX_IMAGE_BYTES + 1)
            .expect("grow file");
        assert_eq!(code(validate_image(&path)), Some("file_too_big"));
    }

    #[test]
    fn sl_1_reserved_device_names_are_refused() {
        for name in [
            "CON", "con.png", "NUL.png", "Aux.jpg", "COM1.png", "lpt9.bmp", "PRN",
        ] {
            assert!(is_reserved_name(name), "{name} must be reserved");
        }
        for name in [
            "console.png",
            "COM10.png",
            "COM0.png",
            "logo.png",
            "LPT.png",
        ] {
            assert!(!is_reserved_name(name), "{name} must be allowed");
        }
        assert_eq!(
            code(validate_image(Path::new("CON.png"))),
            Some("file_name_not_allowed")
        );
    }

    #[test]
    fn sl_1_device_namespace_paths_are_refused() {
        for path in [
            r"\\.\COM1\a.png",
            r"\\?\GLOBALROOT\Device\a.png",
            "//./pipe/a.png",
        ] {
            assert_eq!(
                code(validate_image(Path::new(path))),
                Some("file_name_not_allowed"),
                "{path}"
            );
        }
    }

    #[test]
    fn sl_1_errors_name_the_file_but_never_its_folder() {
        let dir = temp();
        let path = write(dir.path(), "secret.txt", b"x");
        let err = validate_image(&path).expect_err("refused");
        assert!(err.message.contains("secret.txt"));
        assert!(!err
            .message
            .contains(&dir.path().to_string_lossy().into_owned()));
        assert!(!err.suggested_fix.is_empty());
    }
}
