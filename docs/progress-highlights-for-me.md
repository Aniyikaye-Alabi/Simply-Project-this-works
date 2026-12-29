# Progress Highlights

A short, dated log of everything done on SimplyProject, newest at the bottom. Each entry is about 50 words. Add a new entry whenever something is added, updated or changed.

## 2026-10-29

**1. Project instructions written.** Read the PRD and created `AGENTS.md` at the project root. It sets the rules for building safely: the resolver as the core rule, architecture limits, a pre-commit checklist, a layered test plan, security rules for remote projection, performance targets, and a step-by-step agent workflow.

**2. PRD moved to docs.** You moved the PRD into the `docs` folder. I updated the path in `AGENTS.md` to `docs/SimplyProject PRD.md`, removing the "currently in the root" note. I also checked the machine: Node 24 and git were installed, but Rust was not, so the Rust scaffold had to wait.

**3. Repository set up.** Ran `git init` and added `.gitignore` (build output, secrets, certificates), `CHANGELOG.md`, and an empty `docs/adr/` folder for future decision records. No commit has been made yet. Nothing has been pushed anywhere.

**4. UI scaffold built.** Created `app/ui` with React 18, TypeScript, Vite and Tailwind. Added a strict content security policy, strict TypeScript settings, and ESLint that rejects warnings. Installed Zustand for state. The page is a simple shell with a header and the "Drop files here, or press Add" empty-state hint.

**5. Light and dark theme added.** Put the PRD colour tokens into `index.css` as CSS variables for light and dark. Built a theme switch (Light, Dark, Match Windows) that applies instantly, remembers the choice, and still works if browser storage is blocked. All text lives in `en.json`, ready for translation.

**6. UI tests added and passing.** Wrote five tests: theme resolution, switching and saving, blocked storage, a check that no on-screen text uses banned jargon, and an automated accessibility check. Lint, typecheck, tests, build and `npm audit` all passed. One deviation: the accessibility test checks `violations` directly, not the jest-axe matcher.

**7. CI workflow created.** Added `.github/workflows/ci.yml`. UI jobs run lint, types, tests, accessibility, build and audit, plus a secret scan. Rust jobs (fmt, clippy, test, `cargo deny`) and the installer build switch on automatically once `Cargo.toml` and the Tauri config exist. It has not run on GitHub yet.

**8. Rust setup guidance given.** Gave you step-by-step instructions to install the C++ build tools and Rust on Windows. They covered the toolchain, clippy, rustfmt, `cargo-audit` and `cargo-deny`, plus how to verify each one. You installed Rust on your side and reported errors setting up the toolchain.

## 2026-11-06

**9. Install failure diagnosed.** Found that `rustup` and the C++ build tools were installed correctly, but no toolchain was downloaded. The install failed with "not enough space on the disk". The C: drive had only 0.13 GB free out of about 476 GB, so Rust could not unpack.

**10. Disk space freed.** Checked two large Temp folders, `buuz5wps` (4.1 GB) and `0pt4n1tm` (3.0 GB). They held old Visual Studio and .NET installer caches and had not been touched for days. With your approval I deleted both folders. Free space on C: rose to 7.55 GB.

**11. Rust toolchain installed.** Reran the install now that space was free. Rust 1.99.1 was installed with cargo 1.99.1, clippy 0.1.99 and rustfmt 1.10.0, all on the 64-bit MSVC target. I confirmed each version by running it. About 6 GB remained free afterwards.

**12. Linker error traced.** The security tools failed to build with `cannot open file 'msvcrt.lib'`. Rust picks the newest Visual Studio, VS 2026 Community, whose x64 libraries are missing, probably from an install interrupted by the full disk. Your VS 2022 Build Tools and Windows SDK are intact.

**13. Security tools installed.** Built `cargo-audit` 0.22.2 and `cargo-deny` 0.20.2 using the VS 2022 Build Tools environment. The build took about 13 minutes. Both tools ran with `--version` afterwards. These will scan dependencies for known vulnerabilities and licence problems before each commit and in CI.

**14. Build helper script added.** Created `scripts/dev-shell.cmd`, which loads the working VS 2022 environment before running a command, for example `scripts\dev-shell.cmd cargo build`. It is a workaround. The permanent fix is repairing VS 2026 Community in Visual Studio Installer, after which the script can be deleted.

## 2026-11-07

**15. Progress log started.** Created this file, `docs/progress-highlights-for-me.md`, at your request. It records past work from memory plus all future changes, with a date on each entry and about 50 words per entry. From now on I add an entry for each addition, update or change.

**16. Cargo workspace scaffolded.** Created the root `Cargo.toml` with seven crates: sp-core, sp-display, sp-capture, sp-media, sp-remote, sp-audio and sp-signal-server. Each has a short purpose note. Added `rust-toolchain.toml`, `rustfmt.toml` and `clippy.toml`. Release builds keep panic unwinding so the output window can survive a crash.

**17. Strict safety lints enforced.** Workspace lints now deny `unwrap`, `expect`, `panic`, unchecked indexing, `todo` and `dbg!` in normal code. Tests are exempt. This enforces the AGENTS.md rule against crashes on user input, files, devices and network paths. Missing documentation raises a warning.

**18. First real code: UserError.** Added `UserError` to sp-core, holding a stable code, a plain-language message and a suggested fix. It is the error type every future command will return. One test checks that its text reads "message, then fix". sp-core still depends on nothing else.

**19. Dependency policy added.** Created `deny.toml`: only allow-listed licences (MIT, Apache-2.0, BSD and similar), crates.io as the only source, no yanked crates, and no wildcard versions for registry crates. Our own workspace paths are exempt. Our crates stay unlicensed until the pricing question is decided.

**20. Rust checks all passing.** Ran fmt, clippy with warnings denied, tests (1 passed), `cargo audit` (no vulnerabilities across 7 crates) and `cargo deny` (advisories, bans, licences, sources all ok). rustfmt reformatted one line, and a deny setting was adjusted for path crates. Free space rose to about 10.9 GB.

## 2026-11-12

**21. Tauri app shell added.** Created `app/src-tauri` with the Tauri 2 setup: build script, config, entry point and library. Added it to the Cargo workspace and installed the Tauri tools in the UI project. The window is named SimplyProject, with a minimum size of 800 by 560. A startup failure exits cleanly instead of crashing.

**22. App locked down.** The shell has a strict content security policy and no global scripting access. Its permissions file gives the control window only the basic core permissions. The output window will get its own, smaller set in Step 2. The installer targets Windows only and downloads the web-view helper if it is missing.

**23. App icons made.** Windows needs an icon to build, so I drew a simple green circle with an eye as a placeholder and generated every icon size from it. I deleted the Android and iOS icons the tool also made, since this app is Windows-only. Replace the placeholder with real artwork before release.

**24. Checks passed with Tauri.** Fmt, clippy with warnings denied, and tests all passed. `cargo audit` found no vulnerabilities across 427 crates, only two warnings in Linux-only libraries. `cargo deny` passed. One lint fix was needed: two files lacked a short top comment. The build script folder bug was also fixed.

**25. Installer built and app launched.** Built a debug installer, `SimplyProject_0.0.0_x64-setup.exe` (2.4 MB). I ran the app: a window titled SimplyProject opened, used about 28 MB, and closed cleanly. I did not click inside the window, so the theme switch there is untested. CI's installer step was corrected to match.

## 2026-11-22

**26. Git rules recorded.** Added the GitHub repo URL and your workflow to `AGENTS.md` (section 4.3.1): every push uses its own typed branch such as `feat/...` or `chore/...`, then a PR into `dev`. No Claude co-author lines, no secrets in git, and you review or tell me to.

**27. Secret protection tightened.** Expanded `.gitignore` to ignore env files, keys, certificates, signing material and local Claude settings. I checked the project for such files before committing and found none. The first commit and push follow, so you can watch the pipeline run.

## 2026-11-23

**28. First pipeline run.** The first CI run failed because `ci.yml` used `hashFiles` in job conditions, which GitHub rejects. I removed them and the jobs ran. UI, Rust checks, secret scan and installer build passed. Only the dependency check failed, on a new advisory against the `url` crate.

**29. Vulnerable dependency fixed.** Advisory RUSTSEC-2026-0592 hit `url` 2.5.8. I updated it to 2.5.9 (and `form_urlencoded` 1.2.3). Locally `cargo deny` now passes, and fmt, clippy and tests are green. Pushed to PR #1 to re-run CI.

## 2026-11-24

**30. Resolver built (M1 start).** Added the resolver to `sp-core`: `Item`, `CueStack` (add, remove, eye, reorder) and `resolve`, which picks blackout, frozen frame, first ready item, or standby. 28 tests pass, including property tests. CI passed on the earlier PR; this work is on branch `feat/sl-6-resolver-in-sp-core`.

**31. Second advisory fixed.** `cargo deny` and `cargo audit` flagged `cookie` 0.18.2 (RUSTSEC-2026-0594). It cannot affect Windows, but CI would fail. Updated to 0.18.3. Also recorded one decision in ADR 0001: freeze with no frame to hold falls back to the normal rule.

## 2026-11-25

**32. Display logic built (M1).** `sp-display` now has the `DisplayProvider` trait, a scriptable fake, and the pure rules: preselect the projector, number screens for Identify, detect plug and unplug, pause and resume on the same screen by id, and block going live on the app's own screen. 26 tests pass. No Windows code yet.

## 2026-12-02

**34. Show list UI built.** The window now has a live preview and a show list: Add button and file drop, rows with thumbnail, name, badge, eye and remove, and drag to reorder by mouse or keyboard. Rust decides everything shown. 23 UI tests pass, plus accessibility checks. Not yet seen in the real window.

**35. Installer build fixed.** CI's installer step failed: the Rust Tauri crate moved to 2.13.0 when the dialog plugin was added, but the npm packages were 2.12.4, and Tauri refuses a mismatch. Updated `@tauri-apps/api` and `@tauri-apps/cli` to 2.13.0. UI checks pass locally. Pushed to the same PR.

**36. Yanked dependency fixed.** CI's dependency check failed because `pin-project-lite` 0.2.17 had been withdrawn from crates.io, and our policy rejects withdrawn versions. Updated it to 0.2.19. My local check had only shown it as a warning. The installer build now passes with the Tauri fix. Pushed to PR #6.

**37. Windows display code started.** `sp-display` can now ask Windows for the real screens: each gets a stable device-path id, position, size, scaling and a main-screen flag, and the control window's screen can be found. The few `unsafe` calls sit in one file. On your PC it listed 2 screens.

**38. Pictures blocked in the app window, fixed.** Running the app showed the page had its own, stricter security policy, which blocked thumbnails, the preview and the fast link to Rust. I made it match the app's policy and added a test. You confirmed pictures show.

**39. Dependency advisories fixed.** CI failed because `serde` 1.0.229 was withdrawn, and new advisories hit `serde_json` 1.0.154. Updated `serde` to 1.0.230 and `serde_json` to a fixed version. Format, lint, tests, deny and audit pass locally.

**40. Output window built.** A "Start showing" button now puts your picture fullscreen on the second screen, with black standby when all eyes are off. It refuses your own screen, pauses on unplug and resumes on replug. The output window can only receive pictures. Needs your check on the real screen.

**41. Output window confirmed on your monitor.** You ran the checks with the second screen connected and they all passed: showing, switching pictures, black standby and unplug handling. This is the first time pictures reached a real second screen.

**42. Screen picker and Identify added.** "Show on" now lists every screen with a number and size, and you can pick one, even while showing. Identify flashes each number for 3 seconds. Screen thumbnails come later with screen capture. Needs your check.

**43. Screen picker confirmed.** You checked it with your monitor connected: both screens were listed and Identify worked. The screen picker is done apart from thumbnails, which need screen capture.

**44. "Extend my screens" added.** When only one screen is found, a card now says to connect a projector, with a button that switches Windows to Extend and a link to Display settings. Automated tests never change your real screens, so it needs your check.

**45. Extend my screens confirmed.** You tested it on your PC: the card appeared in Duplicate mode, the button switched to Extend, and the Display settings link worked. That finishes the M1 features. The M1 exit check is next.

**46. M1 exit check written.** Added a test that drives 3 images through eyes, drag, delete and remove against a fake projector and checks the output equals the resolver each step. Wrote the manual checklist with what you verified and what is still untested.

**47. Milestone 2 started.** M1 is merged. First M2 piece: `sp-capture` now has the capture seam with a fake, the picker grouping, the rule that the audience screen and our own windows cannot be captured, and how minimised or closed windows affect a row. 7 tests pass. No real capture yet.

**48. Latency spike started.** First spike step: a small test program that captures a window or screen you pick for 10 seconds and reports how many frames per second arrive, how old each frame is, and how long copying it off the graphics card takes. It needs you to run it.

**49. Capture results and the drawing test (22 Dec 2026).** Your numbers: 41 to 51 frames per second and a 4.7 ms copy, so capture is fast enough. The frame-age figure was wrong (two clocks). I built a second test that draws the picked window on your second monitor with wgpu, so we can judge the real delay by filming both screens.

**50. Capture decision recorded (24 Dec 2026).** Your tests pass the 100 ms bar: about 48 ms laptop to monitor, 42 frames per second. ADR 0004 records the choice to draw local capture natively with wgpu, skip the WebRTC loopback for now, and keep WebRTC for remote projection in M5.

**51. Window list built (24 Dec 2026).** The app can now list your open windows for the picker: program name, title and size, skipping hidden helper windows. Minimised windows report their restored size. It also tells if a window closed or was minimised. On your PC it found 5 windows. No screen or button yet.

**52. CI clippy failure fixed (24 Dec 2026).** GitHub’s newer Rust checker flagged test code placed before other code in one display file. I moved the tests to the end. My PC’s Rust version did not show it. No behaviour changed; display tests still pass (44).

**53. Preview pictures built (25 Dec 2026).** The app can now take a small preview picture of any open window or screen, shrunk to fit 320 by 180 and kept in the right shape. On your PC it took 0.2 to 0.3 seconds each and the colours matched. A window that is minimised or not drawing gets no picture instead of an error. No picker screen yet.

**54. Picker backend wired (25 Dec 2026).** The app now has two commands for the picker: one lists screens and windows, the other gives a preview picture. The screen your audience sees and SimplyProject’s own windows are marked blocked, with a reason, and get no preview. Only the main window can call them. No picker screen yet.

**55. Picker screen built (25 Dec 2026).** There is now an “Add window or screen” button next to Add. It opens a window with your screens and open windows as cards with live previews that refresh every few seconds. The audience screen and SimplyProject itself are greyed out with a reason. Choosing one does not add it yet; that is the next step.

**56. Picker arrow keys fixed (25 Dec 2026).** You found that Up and Down moved sideways through the picker cards. That was not intended: the cards behave like radio buttons, which follow reading order. Up and Down now jump a row, Left and Right still move along the row, and the focus stays put at the top and bottom.

**57. Windows and screens join the show list (25 Dec 2026).** In the picker, choose a window or screen and press Add: it becomes a row with a live picture, eye off. If the window is minimised the row says so and keeps its last picture; if it closes the row turns Not available and the next item takes over. It is not on the projector yet; that is the last piece.

**58. Closed window shows at once (25 Dec 2026).** You found that a visible window row only turned Not available after you switched its eye off. The app already knew; the screen just was not asking. The list now re-checks every second while it holds a window or screen, so closing or minimising shows within about a second. Two new tests cover it.

**59. Live windows on the projector (25 Dec 2026).** A window or screen you added now appears on the projector when its eye is on and it is first in line. It is drawn by a second, native layer over the output window. Switching to and from pictures is meant to be flash-free, and both output windows are hidden from screen capture. Needs your second monitor to confirm.

**60. Live window fixes (29 Dec 2026).** The live window now fills the whole second monitor. Stopping and starting again no longer loses it: the live layer is kept and only hidden, because Windows allows one window loop per app run. A minimised window keeps its last picture, as planned.

## Open items

- Theme switch inside the real app window needs a quick manual check (run `npm run tauri dev` from `app/ui`).
- PR #1 (`chore/project-scaffold` into `dev`) is open and waiting for CI to go green and for your review.
- Visual Studio 2026 still needs repair so `dev-shell.cmd` can go.
- Replace the placeholder icon before release.
- Dev-only npm warning: `minimatch` inside ESLint. It does not ship in the app, and the fix is a breaking ESLint change.
- Disk: about 12 GB free.
- To do (decide later): the mouse pointer. Today a live window shows the presenter's pointer, so a minimised window freezes it on the projector. Hiding it would hurt presenters who point things out in a drawing or design app. Options: a per-item "show pointer" choice, or hide it only while the window is minimised or paused. Needs a PRD decision (CAP-2, CAP-4).
