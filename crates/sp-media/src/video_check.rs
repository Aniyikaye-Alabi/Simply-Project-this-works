//! Checks a file before it becomes a video item (PRD SL-2, SL-8; AGENTS.md section 7.2).
//!
//! Like the picture check, this only reads a few header bytes and file metadata. It never
//! decodes the video: playing is the system's job, and a file the system cannot play
//! becomes a row that is flagged, never an error on the audience's screen.

use std::fs;
use std::path::{Path, PathBuf};

use sp_core::UserError;

use crate::image_check::{cannot_use, is_device_path, is_reserved_name, read_header};

/// Largest video file accepted (8 GB). Bigger files are refused, not loaded.
pub const MAX_VIDEO_BYTES: u64 = 8 * 1024 * 1024 * 1024;

/// File extensions accepted as videos (lower case). The file picker uses the same list.
pub const VIDEO_EXTENSIONS: &[&str] = &["mp4", "m4v", "mov", "webm", "mkv"];

/// The container families we recognise by their first bytes (PRD SL-2).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VideoKind {
    /// MP4 or MOV: an ISO "ftyp" box at the start.
    Mp4,
    /// WebM or MKV: a Matroska "EBML" header at the start.
    Matroska,
}

/// A file that passed the checks.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VideoInfo {
    /// The resolved path of the file.
    pub path: PathBuf,
    /// The file name, shown on the row.
    pub name: String,
    /// The detected container family.
    pub kind: VideoKind,
}

/// Recognise a video container from the first bytes of a file. Returns `None` for
/// anything else.
#[must_use]
pub fn sniff_video(header: &[u8]) -> Option<VideoKind> {
    if header.get(4..8) == Some(b"ftyp".as_slice()) {
        Some(VideoKind::Mp4)
    } else if header.starts_with(&[0x1A, 0x45, 0xDF, 0xA3]) {
        Some(VideoKind::Matroska)
    } else {
        None
    }
}

fn kind_for_extension(extension: &str) -> Option<VideoKind> {
    match extension.to_ascii_lowercase().as_str() {
        "mp4" | "m4v" | "mov" => Some(VideoKind::Mp4),
        "webm" | "mkv" => Some(VideoKind::Matroska),
        _ => None,
    }
}

/// Check that `path` is a real video file we support: a safe name, a supported
/// extension, a sensible size, and a header that matches the extension.
///
/// # Errors
/// Returns a plain-language [`UserError`] naming the file (never its folder) and what
/// to do next.
pub fn validate_video(path: &Path) -> Result<VideoInfo, UserError> {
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
                "Use an MP4, MOV, WEBM or MKV video.",
                "video_unsupported",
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
            "Pick a video file.",
            "file_missing",
        ));
    }
    if metadata.len() == 0 {
        return Err(cannot_use(
            &name,
            "The file is empty.",
            "Pick a different video.",
            "file_not_a_video",
        ));
    }
    if metadata.len() > MAX_VIDEO_BYTES {
        return Err(cannot_use(
            &name,
            "The file is too big.",
            "Use a video under 8 GB.",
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
    if sniff_video(&header) != Some(expected) {
        return Err(cannot_use(
            &name,
            "It doesn't look like a real video of that type.",
            "Open it in a video program and save it as an MP4.",
            "file_not_a_video",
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
    Ok(VideoInfo {
        path: resolved,
        name,
        kind: expected,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;

    const MP4: &[u8] = b"\0\0\0\x20ftypisom\0\0\0\0";
    const MOV: &[u8] = b"\0\0\0\x14ftypqt  \0\0\0\0";
    const MKV: &[u8] = &[0x1A, 0x45, 0xDF, 0xA3, 0x9F, 0x42, 0x86, 0x81];

    fn write(dir: &Path, name: &str, bytes: &[u8]) -> PathBuf {
        let path = dir.join(name);
        let mut file = File::create(&path).expect("create test file");
        file.write_all(bytes).expect("write test file");
        path
    }

    fn temp() -> tempfile::TempDir {
        tempfile::tempdir().expect("temp dir")
    }

    fn code(result: Result<VideoInfo, UserError>) -> Option<&'static str> {
        result.err().map(|e| e.code)
    }

    #[test]
    fn sl_2_sniff_recognises_both_container_families() {
        assert_eq!(sniff_video(MP4), Some(VideoKind::Mp4));
        assert_eq!(sniff_video(MOV), Some(VideoKind::Mp4));
        assert_eq!(sniff_video(MKV), Some(VideoKind::Matroska));
    }

    #[test]
    fn sl_2_sniff_rejects_everything_else() {
        assert_eq!(sniff_video(b""), None);
        assert_eq!(sniff_video(b"MZ\x90\x00"), None);
        assert_eq!(sniff_video(b"%PDF-1.7"), None);
        assert_eq!(sniff_video(b"\0\0\0\x20fty"), None);
        assert_eq!(sniff_video(&[0x1A, 0x45]), None);
    }

    #[test]
    fn sl_8_a_real_video_is_accepted_for_every_extension() {
        let dir = temp();
        for (name, bytes) in [
            ("a.mp4", MP4),
            ("b.M4V", MP4),
            ("c.mov", MOV),
            ("d.webm", MKV),
            ("e.mkv", MKV),
        ] {
            let info = validate_video(&write(dir.path(), name, bytes)).expect(name);
            assert_eq!(info.name, name);
            assert!(info.path.is_absolute());
        }
    }

    #[test]
    fn sl_2_unsupported_extension_is_refused() {
        let dir = temp();
        let path = write(dir.path(), "clip.avi", MP4);
        assert_eq!(code(validate_video(&path)), Some("video_unsupported"));
        let path = write(dir.path(), "noext", MP4);
        assert_eq!(code(validate_video(&path)), Some("video_unsupported"));
    }

    #[test]
    fn sl_2_extension_must_match_the_content() {
        let dir = temp();
        let exe = write(
            dir.path(),
            "evil.mp4",
            b"MZ\x90\x00\x03\x00\x00\x00\0\0\0\0",
        );
        assert_eq!(code(validate_video(&exe)), Some("file_not_a_video"));
        // A Matroska file renamed to .mp4, and an MP4 renamed to .mkv.
        let wrong = write(dir.path(), "wrong.mp4", MKV);
        assert_eq!(code(validate_video(&wrong)), Some("file_not_a_video"));
        let wrong = write(dir.path(), "wrong.mkv", MP4);
        assert_eq!(code(validate_video(&wrong)), Some("file_not_a_video"));
    }

    #[test]
    fn sl_8_missing_empty_and_folder_are_refused_politely() {
        let dir = temp();
        assert_eq!(
            code(validate_video(&dir.path().join("gone.mp4"))),
            Some("file_missing")
        );
        let empty = write(dir.path(), "empty.mp4", b"");
        assert_eq!(code(validate_video(&empty)), Some("file_not_a_video"));
        let folder = dir.path().join("folder.mp4");
        fs::create_dir(&folder).expect("make folder");
        assert_eq!(code(validate_video(&folder)), Some("file_missing"));
    }

    #[test]
    fn sl_2_reserved_and_device_names_are_refused() {
        let dir = temp();
        let path = write(dir.path(), "NUL.mp4", MP4);
        assert_eq!(code(validate_video(&path)), Some("file_name_not_allowed"));
        assert_eq!(
            code(validate_video(Path::new(r"\\.\pipe\clip.mp4"))),
            Some("file_name_not_allowed")
        );
    }

    #[test]
    fn sl_8_errors_name_the_file_never_its_folder() {
        let dir = temp();
        let path = write(dir.path(), "talk.mp4", b"not a video at all");
        let error = validate_video(&path).expect_err("refused");
        assert!(error.message.contains("talk.mp4"));
        assert!(!error.message.contains(&*dir.path().to_string_lossy()));
    }
}
