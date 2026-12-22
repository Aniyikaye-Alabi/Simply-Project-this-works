import { invoke } from "@tauri-apps/api/core";
import type { ErrorView } from "./types";

export interface Screen {
  id: string;
  /** The number "Identify" flashes on this screen. */
  number: number;
  name: string;
  width: number;
  height: number;
  /** True if the app itself is on this screen. */
  isThisScreen: boolean;
}

export interface OutputStatus {
  state: "off" | "live" | "paused";
  /** `null` means there is no second screen. */
  selectedId: string | null;
  screens: Screen[];
  reason: ErrorView | null;
}

export interface OutputApi {
  status(): Promise<OutputStatus>;
  start(): Promise<OutputStatus>;
  stop(): Promise<OutputStatus>;
  choose(id: string): Promise<OutputStatus>;
  identify(): Promise<void>;
  extendScreens(): Promise<OutputStatus>;
  openDisplaySettings(): Promise<void>;
}

export const tauriOutputApi: OutputApi = {
  status: () => invoke<OutputStatus>("output_status"),
  start: () => invoke<OutputStatus>("output_start"),
  stop: () => invoke<OutputStatus>("output_stop"),
  choose: (id) => invoke<OutputStatus>("output_choose", { id }),
  identify: () => invoke("output_identify"),
  extendScreens: () => invoke<OutputStatus>("output_extend_screens"),
  openDisplaySettings: () => invoke("output_open_display_settings"),
};
