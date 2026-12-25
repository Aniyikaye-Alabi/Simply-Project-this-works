import { invoke } from "@tauri-apps/api/core";
import type { AddResult, ErrorView } from "./types";

/** One screen or window in the picker (app/src-tauri/src/capture.rs). */
export interface PickerEntry {
  /** Opaque. Send it back unchanged. */
  id: string;
  title: string;
  /** The program a window belongs to. */
  app: string | null;
  width: number;
  height: number;
  /** Why it cannot be picked, in plain words. `null` means it can be. */
  blocked: ErrorView | null;
}

export interface PickerList {
  screens: PickerEntry[];
  windows: PickerEntry[];
}

export interface Preview {
  /** A PNG the page can show directly. */
  dataUrl: string;
  width: number;
  height: number;
}

export interface CaptureApi {
  sources(): Promise<PickerList>;
  /** Rejects when there is no picture (minimised, not drawing, gone). */
  preview(id: string): Promise<Preview>;
  /** Put the chosen screen or window in the show list, eye off. */
  add(id: string): Promise<AddResult>;
}

export const tauriCaptureApi: CaptureApi = {
  sources: () => invoke<PickerList>("capture_sources"),
  preview: (id) => invoke<Preview>("capture_thumbnail", { id }),
  add: (id) => invoke<AddResult>("capture_add", { id }),
};
