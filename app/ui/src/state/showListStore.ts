import { create } from "zustand";
import { tauriApi, toErrorView } from "../api/showListApi";
import type { AddResult, ErrorView, PlaybackPatch, ShowListApi, ShowListView } from "../api/types";

interface ShowListState {
  view: ShowListView | null;
  errors: ErrorView[];
  api: ShowListApi;
  load(): Promise<void>;
  /** Quietly re-read the list so a closed window shows up at once. Never shows an error. */
  poll(): Promise<void>;
  addPaths(paths: string[]): Promise<void>;
  addWithPicker(): Promise<void>;
  setVisible(id: number, visible: boolean): Promise<void>;
  /** Called once, when a drag is dropped (SL-4). Never during the drag. */
  commitMove(from: number, to: number): Promise<void>;
  remove(id: number): Promise<void>;
  setVideo(id: number, patch: PlaybackPatch): Promise<void>;
  skipVideo(id: number, seconds: number): Promise<void>;
  dismissErrors(): void;
}

export const useShowList = create<ShowListState>((set, get) => {
  /** Run a call that returns the new list. On failure, show the reason and re-sync. */
  async function updateView(run: (api: ShowListApi) => Promise<ShowListView>) {
    try {
      set({ view: await run(get().api) });
    } catch (error) {
      set({ errors: [toErrorView(error)] });
      await get().load();
    }
  }

  async function updateFromAdd(run: (api: ShowListApi) => Promise<AddResult>) {
    try {
      const result = await run(get().api);
      set({ view: result.view, errors: result.errors });
    } catch (error) {
      set({ errors: [toErrorView(error)] });
    }
  }

  return {
    view: null,
    errors: [],
    api: tauriApi,
    async load() {
      try {
        set({ view: await get().api.get() });
      } catch (error) {
        set({ view: { rows: [], onScreen: null }, errors: [toErrorView(error)] });
      }
    },
    async poll() {
      try {
        set({ view: await get().api.get() });
      } catch {
        // The next poll tries again; a hiccup must not wipe the list or nag the user.
      }
    },
    addPaths: (paths) => updateFromAdd((api) => api.add(paths)),
    addWithPicker: () => updateFromAdd((api) => api.addWithPicker()),
    setVisible: (id, visible) => updateView((api) => api.setVisible(id, visible)),
    async commitMove(from, to) {
      // Show the new order at once so the row does not jump back while Rust answers.
      const current = get().view;
      if (current) {
        const rows = [...current.rows];
        const [moved] = rows.splice(from, 1);
        if (moved) rows.splice(to, 0, moved);
        set({ view: { ...current, rows } });
      }
      await updateView((api) => api.move(from, to));
    },
    remove: (id) => updateView((api) => api.remove(id)),
    setVideo: (id, patch) => updateView((api) => api.setVideo(id, patch)),
    async skipVideo(id, seconds) {
      // A missed skip is harmless: the video simply carries on.
      try {
        await get().api.skipVideo(id, seconds);
      } catch {
        // Nothing to show.
      }
    },
    dismissErrors: () => set({ errors: [] }),
  };
});
