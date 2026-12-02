# 0002. Thumbnails and the preview use Tauri's asset protocol, scoped to added files

## Context

The control window must show a picture for each row and a larger preview (SL-3, SL-7).
Web content cannot read local files. The options were:

1. Tauri's asset protocol, allowed only for specific files.
2. Rust decoding each image and sending a small thumbnail to the window.

Option 2 needs an image-decoding dependency, which is attack surface (AGENTS.md section 7.2).

## Decision

Use the asset protocol, with an **empty static scope**. A file is allowed at run time, one
file at a time, only after it was added by the user and passed `sp-media::validate_image`.
The Content Security Policy allows `asset:` and `http://asset.localhost` for images only.
The file picker is opened from Rust, so the window has no general dialog permission.

## Consequences

- No image decoder in Rust yet. The webview shows the original file, scaled by CSS, so
  very large pictures cost memory in the window. Real thumbnails (bounded decode, with a
  fuzz target) should come with the media milestone (M2).
- A compromised page could read only files the user already added.
- The output window does not get this access. It will get its own, smaller capability.
- Scope entries last until the app closes. Removing a row does not revoke its entry
  (Tauri has no per-file revoke). Worth revisiting before release.
