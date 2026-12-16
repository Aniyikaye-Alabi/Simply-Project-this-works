import { invoke } from "@tauri-apps/api/core";
import type { ErrorView } from "./types";

export interface OutputStatus {
  state: "off" | "live" | "paused";
  /** `null` means there is no second screen. */
  screenName: string | null;
  reason: ErrorView | null;
}

export interface OutputApi {
  status(): Promise<OutputStatus>;
  start(): Promise<OutputStatus>;
  stop(): Promise<OutputStatus>;
}

export const tauriOutputApi: OutputApi = {
  status: () => invoke<OutputStatus>("output_status"),
  start: () => invoke<OutputStatus>("output_start"),
  stop: () => invoke<OutputStatus>("output_stop"),
};
