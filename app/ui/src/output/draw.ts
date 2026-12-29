export interface Frame {
  kind: "standby" | "image" | "video";
  path: string | null;
}

/** How many videos stay loaded so one that comes back resumes where it was (SL-8). */
const KEEP_VIDEOS = 3;

/**
 * Draws frames into `root`. Standby is plain black. A new picture or video replaces the
 * old one only once it has loaded, so the audience never sees a blank or half-drawn
 * screen. Anything that cannot load leaves black, never a broken-image icon.
 *
 * A video plays when it is on screen. When something else takes over it is paused, not
 * reset, so it carries on from the same spot when it comes back (SL-8).
 */
export function createDrawer(root: HTMLElement, toSrc: (path: string) => string) {
  let wanted: string | null = null;
  let playing: HTMLVideoElement | null = null;
  const videos = new Map<string, HTMLVideoElement>();

  const forget = (path: string) => {
    const video = videos.get(path);
    if (!video) return;
    video.pause();
    video.removeAttribute("src");
    video.load();
    videos.delete(path);
  };

  const keepFew = (current: string) => {
    for (const path of videos.keys()) {
      if (videos.size <= KEEP_VIDEOS) return;
      if (path !== current) forget(path);
    }
  };

  const play = (video: HTMLVideoElement) => {
    // If Windows refuses to start it with sound, a silent picture beats a black screen.
    video.play().catch(() => {
      video.muted = true;
      video.play().catch(() => undefined);
    });
  };

  const drawVideo = (path: string, key: string) => {
    let video = videos.get(path);
    if (!video) {
      video = document.createElement("video");
      video.playsInline = true;
      video.preload = "auto";
      video.src = toSrc(path);
      videos.set(path, video);
      keepFew(path);
    }
    const ready = video;
    const show = () => {
      if (wanted !== key) return;
      root.replaceChildren(ready);
      playing = ready;
      play(ready);
    };
    if (ready.readyState >= 2) {
      show();
    } else {
      ready.addEventListener("loadeddata", show, { once: true });
      ready.addEventListener(
        "error",
        () => {
          forget(path);
          if (wanted === key) root.replaceChildren();
        },
        { once: true },
      );
    }
  };

  const drawImage = (path: string, key: string) => {
    const image = new Image();
    image.alt = "";
    image.onload = () => {
      if (wanted === key) root.replaceChildren(image);
    };
    image.onerror = () => {
      if (wanted === key) root.replaceChildren();
    };
    image.src = toSrc(path);
  };

  return (frame: Frame) => {
    const path = frame.kind === "standby" ? null : frame.path;
    const key = path === null ? null : `${frame.kind}:${path}`;
    if (key === wanted) return;
    wanted = key;
    playing?.pause();
    playing = null;
    if (path === null || key === null) {
      root.replaceChildren();
    } else if (frame.kind === "video") {
      drawVideo(path, key);
    } else {
      drawImage(path, key);
    }
  };
}
