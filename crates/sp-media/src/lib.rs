//! Thumbnails, PDF page rendering and video preload (PRD SL-2, SL-8, SL-9, PRJ-5).
//!
//! Decoders are attack surface: every parser here must run on bounded resources and
//! have a fuzz target (AGENTS.md section 7.2).

mod image_check;
mod video_check;

pub use image_check::{
    sniff, validate_image, ImageInfo, ImageKind, IMAGE_EXTENSIONS, MAX_IMAGE_BYTES,
};
pub use video_check::{
    sniff_video, validate_video, VideoInfo, VideoKind, MAX_VIDEO_BYTES, VIDEO_EXTENSIONS,
};
