export interface Frame {
  kind: "standby" | "image";
  path: string | null;
}

/**
 * Draws frames into `root`. Standby is plain black. A new picture replaces the old one
 * only once it has loaded, so the audience never sees a blank or half-drawn screen.
 * A picture that cannot load leaves black, never a broken-image icon.
 */
export function createDrawer(root: HTMLElement, toSrc: (path: string) => string) {
  let wanted: string | null = null;

  return (frame: Frame) => {
    const path = frame.kind === "image" ? frame.path : null;
    if (path === wanted) return;
    wanted = path;
    if (path === null) {
      root.replaceChildren();
      return;
    }
    const image = new Image();
    image.alt = "";
    image.onload = () => {
      if (wanted === path) root.replaceChildren(image);
    };
    image.onerror = () => {
      if (wanted === path) root.replaceChildren();
    };
    image.src = toSrc(path);
  };
}
