import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { t } from "../i18n";
import type { ErrorView, ShowListApi } from "./types";

/** True when running inside the SimplyProject app (not a plain browser tab). */
export function insideApp(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function isErrorView(value: unknown): value is ErrorView {
  if (typeof value !== "object" || value === null) return false;
  const v = value as Record<string, unknown>;
  return (
    typeof v.code === "string" &&
    typeof v.message === "string" &&
    typeof v.suggestedFix === "string"
  );
}

/** Turn anything a call can throw into a plain-language error. Never shows raw text. */
export function toErrorView(error: unknown): ErrorView {
  if (isErrorView(error)) return error;
  return {
    code: "unknown",
    message: t("error.genericMessage"),
    suggestedFix: t("error.genericFix"),
  };
}

const notInApp: ErrorView = {
  code: "not_in_app",
  message: t("error.noApp"),
  suggestedFix: t("error.noAppFix"),
};

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
  if (!insideApp()) throw notInApp;
  return invoke<T>(command, args);
}

/** The real calls into the Rust side. */
export const tauriApi: ShowListApi = {
  get: () => call("show_list_get"),
  add: (paths) => call("show_list_add", { paths }),
  addWithPicker: () => call("show_list_add_with_picker"),
  setVisible: (id, visible) => call("show_list_set_visible", { id, visible }),
  move: (from, to) => call("show_list_move", { from, to }),
  remove: (id) => call("show_list_remove", { id }),
  setVideo: (id, patch) => call("show_list_set_video", { id, patch }),
  skipVideo: (id, seconds) => call("show_list_skip_video", { id, seconds }),
};

/** A URL the window can use to draw a file the user added. Empty if unavailable. */
export function fileSrc(path: string): string {
  if (!path || !insideApp()) return "";
  try {
    return convertFileSrc(path);
  } catch {
    return "";
  }
}
