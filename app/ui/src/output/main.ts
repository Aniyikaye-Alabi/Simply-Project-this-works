import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { createDrawer, type Frame } from "./draw";

const draw = createDrawer(document.body, convertFileSrc);
let updated = false;

async function start() {
  await listen<Frame>("frame", (event) => {
    updated = true;
    draw(event.payload);
  });
  await listen<number>("video_skip", (event) => draw.skip(event.payload));
  const first = await invoke<Frame>("output_frame");
  // A pushed frame is newer than the one asked for.
  if (!updated) draw(first);
}

// On any failure the screen simply stays black: the audience never sees an error.
start().catch(() => undefined);
