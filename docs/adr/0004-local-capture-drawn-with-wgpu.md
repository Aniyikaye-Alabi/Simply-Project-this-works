# 0004. Local capture is drawn natively with wgpu

## Context
PRD section 10 gates M2 on a spike: local capture to the output display must take under
100 ms at 1080p30. The plan was loopback WebRTC into the output web page. The fallback
was a native `wgpu` renderer behind `OutputRenderer` (AGENTS.md section 9).

A raw 1080p frame is about 8 MB, so sending frames to the web page needs an encoder
and a large library, or a heavy copy through the web layer.

## Decision
- Local capture (CAP-1 to CAP-5) is drawn by a native `wgpu` renderer. Loopback WebRTC
  is not built for the local path.
- WebRTC stays for remote projection (M5), where compression is needed anyway.
- Only the newest captured frame is kept. Older frames are dropped, never queued.
- Frames are letterboxed, never stretched.

## Evidence (22-24 Dec 2026)
Test PC: Intel HD 630 integrated graphics, laptop screen plus 1920x1080 monitor.
Examples: `crates/sp-capture/examples/capture_latency.rs` and `wgpu_output.rs`.

| Measure | Result | Bar |
|---|---|---|
| Capture rate (1920x1080, YouTube) | 41 to 51 frames per second | 30 or more |
| GPU to memory copy | mean 4.5 to 4.9 ms, worst 18.2 ms | n/a |
| Capture to draw call, inside the app | mean 11.7 ms, 95th 16.6 ms | n/a |
| Laptop clock vs monitor clock, filmed with a phone (4 samples) | 28, 37, 62, 63 ms | under 100 ms |
| Frames shown | 42 per second over 99 s | 30 or more |

Caveats: the phone adds about 17 ms of error at 60 fps, four samples is small, and the
two screens refresh at different moments. One frame in 4183 took 292.8 ms inside the
app (a pause when the picture stopped changing, or start-up). The "frame age" figure in
`capture_latency` is invalid (two clocks with different zero points) and is not used.

## Consequences
- The output window needs a native render path behind `OutputRenderer`. Today it is a
  web page, so M2 adds a `wgpu` renderer next to the Tauri one.
- Cost of the choice: a graphics layer and its supply-chain surface (`wgpu`, `winit`
  and their dependencies) join the app. `cargo audit` currently reports
  `ttf-parser` as unmaintained through the spike's dependencies. Review before shipping.
- The pass is on weak hardware, so better PCs should do the same or better. Re-measure
  on a real projector or TV and on a 4K display before M2 exits.
- Protected (DRM) windows capture as black. That is handled separately (CAP rules).
- A spike frame over about 290 ms must not appear in the real feature. If a source stops
  updating, the last frame stays on screen, as the resolver and ADR 0001 already say.

## Implementation (25 Dec 2026)
- `sp-display::LiveOutputRenderer` joins the existing output window (pictures, standby)
  with a native `wgpu` surface (live windows and screens) behind `OutputRenderer`. The
  session does not know the difference.
- The surface is a second borderless window on the same display, created hidden. It is
  shown only when the first picture of a new stream arrives, so the old content stays up
  until then. When leaving live, the new content goes on the lower window first, then the
  surface is hidden, so there is no gap.
- Each stream has a generation number. Pictures from an older stream are dropped, so a
  late frame can never flash the previous window.
- Both output windows are out of Alt+Tab and the taskbar, never take focus, and are
  excluded from screen capture (`WDA_EXCLUDEFROMCAPTURE`, Windows 10 2004+). The app
  also re-checks at start that a live item is not the audience screen or its own window.
- If the surface cannot be created or a window cannot be captured, the audience sees
  standby, never an error. Pictures keep working.
