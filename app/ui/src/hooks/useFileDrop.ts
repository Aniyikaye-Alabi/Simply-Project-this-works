import { useEffect, useState } from "react";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { insideApp } from "../api/showListApi";

/**
 * Files dragged from Explorer onto the window (SL-1). The app hands over real file
 * paths; Rust checks every one. Returns true while files are hovering, so the list can
 * show a "Drop to add" hint. Does nothing outside the app.
 */
export function useFileDrop(onDrop: (paths: string[]) => void): boolean {
  const [hovering, setHovering] = useState(false);

  useEffect(() => {
    if (!insideApp()) return;
    let cancelled = false;
    let stop: (() => void) | undefined;
    getCurrentWebview()
      .onDragDropEvent((event) => {
        const payload = event.payload;
        if (payload.type === "over" || payload.type === "enter") setHovering(true);
        else if (payload.type === "leave") setHovering(false);
        else if (payload.type === "drop") {
          setHovering(false);
          onDrop(payload.paths);
        }
      })
      .then((unlisten) => {
        if (cancelled) unlisten();
        else stop = unlisten;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      stop?.();
    };
  }, [onDrop]);

  return hovering;
}
