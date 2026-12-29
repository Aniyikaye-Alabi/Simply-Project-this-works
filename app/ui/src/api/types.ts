/** Shapes sent by the Rust side (app/src-tauri/src/show_list.rs). */

export type RowState = "ready" | "loading" | "missing" | "unavailable" | "reconnecting";
export type RowBadge = "none" | "onScreen" | "nextInLine" | "notAvailable";

export interface RowView {
  id: number;
  name: string;
  visible: boolean;
  state: RowState;
  badge: RowBadge;
  /** For drawing a thumbnail only. Never log it. */
  path: string;
  /** A picture file, or a window or screen being captured. */
  kind: "image" | "video" | "capture";
  /** For a capture: the id the picker uses. Empty for pictures. */
  source: string;
  /** A captured window that is minimised. Its last picture is kept. */
  minimised: boolean;
  /** For a video: how it plays. `null` for everything else. */
  playback: Playback | null;
}

/** How a video plays while it is on screen. */
export interface Playback {
  paused: boolean;
  looped: boolean;
  muted: boolean;
  /** 0 to 100. */
  volume: number;
}

/** What to change about how a video plays. Anything left out stays as it is. */
export type PlaybackPatch = Partial<Playback>;

export interface ShowListView {
  rows: RowView[];
  /** Id of the row the audience sees, or null for the standby screen. */
  onScreen: number | null;
}

/** A plain-language error: what happened and what to do next. */
export interface ErrorView {
  code: string;
  message: string;
  suggestedFix: string;
}

export interface AddResult {
  view: ShowListView;
  errors: ErrorView[];
}

/** The calls the UI makes. Rust owns the list and the resolver; the UI only draws. */
export interface ShowListApi {
  get(): Promise<ShowListView>;
  add(paths: string[]): Promise<AddResult>;
  addWithPicker(): Promise<AddResult>;
  setVisible(id: number, visible: boolean): Promise<ShowListView>;
  move(from: number, to: number): Promise<ShowListView>;
  remove(id: number): Promise<ShowListView>;
  setVideo(id: number, patch: PlaybackPatch): Promise<ShowListView>;
  /** Jump the video on screen forward or back. Does nothing if it is not on screen. */
  skipVideo(id: number, seconds: number): Promise<void>;
}
