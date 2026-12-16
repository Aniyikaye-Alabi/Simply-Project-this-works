# 0003. The output window

## Context
The audience screen needs its own borderless window (OUT-4). It must never cover the
control window (OUT-6), must stop when the projector goes away (OUT-5), and should be
able to do as little as possible (AGENTS.md section 7.2).

## Decision
- `sp-display::OutputSession` decides when the window is open; an `OutputRenderer`
  draws it. A fake renderer tests every rule.
- The app lists its commands in `build.rs`, so each window can call only what its
  capability names. The output window may listen for frames and call `output_frame`
  (read-only). It can change nothing.
- A watcher re-checks screens and files every 500 ms. If the chosen screen goes, or
  the control window is moved onto it, the output closes and resumes when safe.
- Showing starts only when the user presses "Start showing".

The "screen number" windows used by Identify match no capability, so they can call
nothing. Identify is refused while showing.

## Consequences
- Every new command must be added to `build.rs` and a capability file.
- Unplug detection can lag by up to 500 ms, during which Windows may move the output
  window. A display-change message would be faster; revisit with hardware results.
- Blackout, freeze, cross-fade and the close-while-live question come in M3.
