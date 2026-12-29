/** How a video plays while it is on screen (SL-8). */
export interface Playback {
  paused: boolean;
  looped: boolean;
  muted: boolean;
  /** 0 to 100. */
  volume: number;
}

export interface Frame {
  kind: "standby" | "image" | "video";
  path: string | null;
  playback?: Playback | null;
}

/** How many videos stay loaded so one that comes back resumes where it was (SL-8). */
const KEEP_VIDEOS = 3;

const DEFAULT_PLAYBACK: Playback = { paused: false, looped: false, muted: false, volume: 100 };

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
  let playback: Playback = DEFAULT_PLAYBACK;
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

  /** Make the video match the settings, starting or holding it as asked. */
  const apply = (video: HTMLVideoElement) => {
    video.loop = playback.looped;
    video.muted = playback.muted;
    video.volume = Math.min(1, Math.max(0, playback.volume / 100));
    if (playback.paused) {
      video.pause();
      return;
    }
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
      apply(ready);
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

  const draw = (frame: Frame) => {
    const path = frame.kind === "standby" ? null : frame.path;
    const key = path === null ? null : `${frame.kind}:${path}`;
    if (frame.kind === "video") playback = frame.playback ?? DEFAULT_PLAYBACK;
    if (key === wanted) {
      // The same video with new settings: change it in place, never reload it.
      if (frame.kind === "video" && playing) apply(playing);
      return;
    }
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

  /** Jump the video on screen forward or back, staying inside the video. */
  const skip = (seconds: number) => {
    if (!playing) return;
    const end = Number.isFinite(playing.duration) ? playing.duration : Number.MAX_SAFE_INTEGER;
    playing.currentTime = Math.min(end, Math.max(0, playing.currentTime + seconds));
  };

  return Object.assign(draw, { skip });
}
