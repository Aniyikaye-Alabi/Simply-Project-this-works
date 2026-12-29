# Changelog

## Unreleased
- M2: video files are checked before they become items (SL-2, SL-8): MP4, M4V, MOV, WEBM, MKV by extension and header, 8 GB limit, same safe-name rules as pictures.
- M2: live windows and screens are drawn on the projector (CAP-2, CAP-3): `LiveOutputRenderer` with a native `wgpu` surface over the output window, newest-frame-only, no flash on switching, output windows excluded from capture. `wgpu`, `winit`, `pollster` are now app dependencies (ADR 0004).
- Fix: a captured window that is closed or minimised now shows on its row within about a second, without touching the eye (A4, CAP-4). The list re-reads itself while it holds any window or screen.
- M2: windows and screens can now be added to the show list (CAP-1, CAP-4): `capture_add` re-checks the pick, rows keep the eye off, show a live picture, a "Window is minimised" badge, and turn Not available when the window closes so the next item takes over. Not drawn on the projector yet (shows standby).
- Fix: in the picker, Up and Down arrows now move between rows of cards instead of sideways (CAP-1).
- M2: "Add window or screen" picker in the control window (CAP-1, CAP-3): Screens and Windows groups with refreshing previews, blocked rows explained, keyboard and screen-reader friendly. Adding to the show list comes next.
- M2: app commands `capture_sources` and `capture_thumbnail` for the picker (CAP-1, CAP-3): screens and windows grouped, the output screen and the app's own windows marked blocked, previews as PNG data URLs. Only the control window may call them.
- M2: `sp-capture` takes small preview pictures of windows and screens (CAP-1): shrink, PNG, `Thumbnailer` trait with fake, Windows capture of one frame. `thumbnails` example saves them. `windows-capture` (MIT) and `png` are now app dependencies.
- M2: `sp-capture` Windows provider lists open windows and reports closed or minimised ones (CAP-1, CAP-4). `list_sources` example prints them.
- Fix: moved the `sp-display` fake's tests to the end of the file so newer Clippy no longer fails CI (`items_after_test_module`).
- M2: ADR 0004 records that local capture is drawn natively with `wgpu` (spike passed, about 48 ms laptop to monitor on Intel HD 630). WebRTC stays for M5 remote.
- M2 spike, step 2: `wgpu_output` example draws a captured window on the second monitor (latest frame only, letterboxed) to check delay against the 100 ms bar. Dev-only dependencies `wgpu`, `winit`, `pollster`; not shipped.
- M2 spike, step 1: `capture_latency` example measures Windows Graphics Capture frame rate, frame age and GPU-to-memory copy cost. Dev-only dependency `windows-capture` (MIT); not shipped.
- M2: `sp-capture` groundwork (CAP-1, CAP-3, CAP-4): the `CaptureProvider` trait with a fake, the picker grouping, the rule that the output screen and our own windows cannot be captured, and how a minimised or closed window affects its row. No Windows capture yet.
- M1 exit check: automated test that drives the show list and a fake projector through drop, eyes, drag, delete and remove, and a manual checklist in `docs/test-plans/m1-exit-check.md`.
- M1: "Extend my screens" (OUT-3): with fewer than two screens, a card offers to switch Windows to Extend, with a link to Display settings.
- M1: "Show on" screen list and Identify button (OUT-2): every screen with its number and resolution; picking one while showing moves the picture there; Identify flashes numbers for 3 seconds and is off while showing. Screen thumbnails wait for capture (M2).
- M1: output window (OUT-1, OUT-4, OUT-5, OUT-6, CTL-4): "Start showing" puts the item on screen, or standby, fullscreen on the second screen. Pauses on unplug and resumes on replug. The output window can only receive frames (ADR 0003).
- Fix (SL-7): the page security policy now matches the app policy, so thumbnails and the preview are no longer blocked. A test keeps the two in step.
- M1: Windows display provider (OUT-1, OUT-2, OUT-5, OUT-6): `WindowsDisplayProvider` lists real screens by device path with position, size, scaling and main-screen flag, and finds which screen the control window is on. First `unsafe` code, confined to one file with `SAFETY:` notes. Includes a `list_displays` example. Output window and Extend mode follow.
- M1: show list UI (SL-1, SL-3 to SL-7): Add button and file drop, rows with thumbnail, badge, eye and remove, keyboard-friendly drag to reorder (commits on drop), live preview, plain-language error banner. Thumbnails use the asset protocol scoped to added files (ADR 0002).
- M1: show list backend (SL-1, SL-3 to SL-6): row badges in `sp-core`, image file checks in `sp-media` (extension, header, size, reserved names), and show-list commands in the app (add, eye, reorder, remove, refresh). UI follows in the next PR.
- M1: `sp-display` logic and fake (OUT-1, OUT-2, OUT-3, OUT-4, OUT-5, OUT-6): `DisplayProvider` trait, `FakeDisplayProvider`, preselect, identify numbers, hot-plug diff, pause/resume by display id, and the go-live check. No Windows implementation or output window yet.
- M1: `sp-core` resolver (SL-4, SL-5, SL-6): `Item`, `CueStack`, `resolve`, with unit and property tests covering every PRD section 4 and section 9 row. See ADR 0001.
- M0: UI scaffold (React + Vite + Tailwind), light/dark theme tokens, CI workflow.
- M0: Tauri 2 app shell (`app/src-tauri`), least-privilege capability, strict CSP, placeholder icons, NSIS debug installer builds.
- M0: Cargo workspace with 7 crates, workspace lints, `UserError` in `sp-core`, `deny.toml` supply-chain policy.
