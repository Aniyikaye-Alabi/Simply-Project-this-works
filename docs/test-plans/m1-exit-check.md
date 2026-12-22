# M1 exit check: images on a second screen

PRD section 10: *drop 3 images, toggle eyes, drag order: projector output matches the
resolver every time, verified by an automated test using a fake display and a manual
test on a real projector.*

## Automated (runs in CI)

| What | Test |
| --- | --- |
| Drop 3 images, eyes, drag, delete a file, remove: the fake projector always shows the resolver's answer | `output::tests::m1_exit_projector_output_matches_the_resolver_every_time` |
| A2 (eyes on 2 and 3, drag 3 above 2), A3 (all eyes off is standby) | `show_list::tests::a2_*`, `a3_*` |
| A6 (one screen: live blocked), OUT-5 unplug and replug, OUT-6 control screen | `sp-display` session and target tests |
| Resolver invariants, including property tests | `sp-core` tests |

## Manual, on real hardware

Status: **Passed** by the owner on their PC with a second monitor, **Not done** otherwise.

| Check | Status |
| --- | --- |
| Second screen detected, listed with number and size (OUT-1, OUT-2) | Passed |
| Identify flashes a number on each screen (OUT-2) | Passed |
| Start showing: picture fullscreen on the second screen, black behind it (OUT-4) | Passed |
| Eye on and drag reorder change the output at once (SL-4, SL-5) | Passed |
| All eyes off shows black standby, never a desktop (A3) | Passed |
| No taskbar, no pointer, not in Alt+Tab on the output (OUT-4) | Passed |
| Unplug pauses, replug resumes (OUT-5) | Passed |
| Control window on the output screen is refused (OUT-6) | Passed |
| Duplicate mode shows the card; Extend my screens switches; settings link opens (OUT-3) | Passed |
| A real **projector** or TV (so far only a monitor was used) | Not done |
| Light and dark themes on the Show on bar | Not done |
| 200% Windows scaling, and a mixed-scaling pair (the laptop screen is not 100%) | Not done |
| Sleep and resume with the output live | Not done |
| Keyboard-only use of the Show on bar | Not done |

## Known gaps carried into M2 or later

- Screen thumbnails in the Show on list need screen capture (M2).
- Show list thumbnails are the full picture scaled down; real thumbnails come in M2.
- `sp-core` has no `Project` type yet; saving and opening are M3 (PRJ-1 to 3).
- Fuzz targets for the image checks, a coverage gate for `sp-core`, and the section 7.3
  security review are not done.
