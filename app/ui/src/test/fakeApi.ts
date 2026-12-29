import type { AddResult, ErrorView, RowView, ShowListApi, ShowListView } from "../api/types";

/**
 * A test double for the Rust side. It is NOT the product rules: the real resolver lives
 * in sp-core and is tested there. This only lets the UI tests run without a window.
 */
export function createFakeApi(initial: RowView[] = []) {
  let rows = [...initial];
  let nextId = 100;
  const calls: string[] = [];
  let failNext: ErrorView | unknown = null;

  function view(): ShowListView {
    const eligible = rows.filter((r) => r.visible && r.state === "ready");
    const onScreen = eligible[0]?.id ?? null;
    return {
      onScreen,
      rows: rows.map((r) => ({
        ...r,
        badge:
          r.id === onScreen
            ? "onScreen"
            : r.id === eligible[1]?.id
              ? "nextInLine"
              : r.visible && r.state !== "ready"
                ? "notAvailable"
                : "none",
      })),
    };
  }

  function maybeFail() {
    if (failNext !== null) {
      const error = failNext;
      failNext = null;
      throw error;
    }
  }

  const addNames = (names: string[]): AddResult => {
    for (const name of names) {
      rows.push({ id: nextId++, name, visible: false, state: "ready", badge: "none", path: `C:\\pics\\${name}`, kind: "image", source: "", minimised: false, playback: null });
    }
    return { view: view(), errors: [] };
  };

  const api: ShowListApi = {
    async get() {
      calls.push("get");
      return view();
    },
    async add(paths) {
      calls.push("add");
      maybeFail();
      return addNames(paths.map((p) => p.split(/[\\/]/).pop() ?? p));
    },
    async addWithPicker() {
      calls.push("addWithPicker");
      maybeFail();
      return addNames(["Welcome.png", "Guest.jpg", "Logo.png"]);
    },
    async setVisible(id, visible) {
      calls.push(`setVisible:${id}:${visible}`);
      maybeFail();
      rows = rows.map((r) => (r.id === id ? { ...r, visible } : r));
      return view();
    },
    async move(from, to) {
      calls.push(`move:${from}:${to}`);
      maybeFail();
      const next = [...rows];
      const [moved] = next.splice(from, 1);
      if (moved) next.splice(to, 0, moved);
      rows = next;
      return view();
    },
    async remove(id) {
      calls.push(`remove:${id}`);
      maybeFail();
      rows = rows.filter((r) => r.id !== id);
      return view();
    },
    async setVideo(id, patch) {
      calls.push(`setVideo:${id}:${JSON.stringify(patch)}`);
      maybeFail();
      rows = rows.map((r) => (r.id === id && r.playback ? { ...r, playback: { ...r.playback, ...patch } } : r));
      return view();
    },
    async skipVideo(id, seconds) {
      calls.push(`skipVideo:${id}:${seconds}`);
    },
  };

  return {
    api,
    calls,
    failNext(error: unknown) {
      failNext = error;
    },
  };
}

export function row(id: number, name: string, extra: Partial<RowView> = {}): RowView {
  return {
    id,
    name,
    visible: false,
    state: "ready",
    badge: "none",
    path: `C:\\pics\\${name}`,
    kind: "image",
    source: "",
    minimised: false,
    playback: null,
    ...extra,
  };
}
