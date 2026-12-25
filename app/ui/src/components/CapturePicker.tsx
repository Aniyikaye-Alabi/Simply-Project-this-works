import { useCallback, useEffect, useRef, useState } from "react";
import type { CaptureApi, PickerEntry, PickerList } from "../api/captureApi";
import { toErrorView } from "../api/showListApi";
import type { ErrorView } from "../api/types";
import { t } from "../i18n";
import { nextVertical } from "./pickerNav";

/** How long to wait between rounds of fresh previews while the picker is open. */
const LIVE_EVERY_MS = 2500;

type Previews = Record<string, string | "none">;

function Group({
  title,
  entries,
  previews,
  selected,
  onSelect,
  onArrow,
}: {
  title: string;
  entries: PickerEntry[];
  previews: Previews;
  selected: string | null;
  onSelect: (id: string) => void;
  onArrow: (event: React.KeyboardEvent<HTMLInputElement>, id: string) => void;
}) {
  if (entries.length === 0) return null;
  return (
    <fieldset className="flex flex-col gap-2">
      <legend className="mb-2 text-base font-semibold">{title}</legend>
      <ul className="grid grid-cols-1 gap-3 sm:grid-cols-2 lg:grid-cols-3">
        {entries.map((entry) => {
          const preview = previews[entry.id];
          const reasonId = `why-${entry.id}`;
          return (
            <li key={entry.id}>
              <label
                className={`flex h-full cursor-pointer flex-col gap-2 rounded-xl border p-2 has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-primary ${
                  selected === entry.id ? "border-primary bg-primary-soft" : "border-border bg-surface-2"
                } ${entry.blocked ? "cursor-not-allowed opacity-60" : ""}`}
              >
                <input
                  type="radio"
                  name="capture-pick"
                  className="sr-only"
                  value={entry.id}
                  checked={selected === entry.id}
                  disabled={entry.blocked !== null}
                  aria-describedby={entry.blocked ? reasonId : undefined}
                  onChange={() => onSelect(entry.id)}
                  onKeyDown={(event) => onArrow(event, entry.id)}
                />
                <span className="flex aspect-video items-center justify-center overflow-hidden rounded-[10px] bg-bg">
                  {preview && preview !== "none" ? (
                    <img src={preview} alt="" className="h-full w-full object-contain" />
                  ) : (
                    <span className="px-2 text-center text-text-muted">
                      {preview === "none" || entry.blocked ? t("capture.noPreview") : t("capture.loadingPreview")}
                    </span>
                  )}
                </span>
                <span className="min-w-0">
                  <span className="block truncate font-medium">{entry.title}</span>
                  <span className="block truncate text-text-muted">
                    {entry.app ? `${entry.app} · ` : ""}
                    {t("capture.size", { width: entry.width, height: entry.height })}
                  </span>
                </span>
                {entry.blocked && (
                  <span id={reasonId} className="text-warn">
                    {entry.blocked.message} {entry.blocked.suggestedFix}
                  </span>
                )}
              </label>
            </li>
          );
        })}
      </ul>
    </fieldset>
  );
}

/**
 * "Add window or screen": a visual picker with live previews (CAP-1). Explains what is
 * blocked (CAP-3) and hands the chosen one to the show list.
 */
export function CapturePicker({
  api,
  onClose,
  onAdd,
  liveMs = LIVE_EVERY_MS,
}: {
  api: CaptureApi;
  onClose: () => void;
  /** Called with the chosen id. The dialog closes after. */
  onAdd: (id: string) => void;
  /** Pause between preview rounds. `null` takes one round only (tests). */
  liveMs?: number | null;
}) {
  const [list, setList] = useState<PickerList | null>(null);
  const [error, setError] = useState<ErrorView | null>(null);
  const [previews, setPreviews] = useState<Previews>({});
  const [selected, setSelected] = useState<string | null>(null);
  const [round, setRound] = useState(0);
  const dialog = useRef<HTMLDivElement>(null);

  // Load the list, again whenever the user presses Refresh.
  useEffect(() => {
    let gone = false;
    api.sources().then(
      (next) => {
        if (gone) return;
        setError(null);
        setList(next);
        setSelected((current) =>
          [...next.screens, ...next.windows].some((e) => e.id === current && !e.blocked) ? current : null,
        );
      },
      (e: unknown) => {
        if (!gone) setError(toErrorView(e));
      },
    );
    return () => {
      gone = true;
    };
  }, [api, round]);

  // Fresh previews, one at a time so the computer is never flooded, until closed.
  useEffect(() => {
    if (!list) return;
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const entries = [...list.screens, ...list.windows].filter((e) => !e.blocked);
    const pass = async () => {
      for (const entry of entries) {
        if (gone) return;
        try {
          const next = await api.preview(entry.id);
          if (!gone) setPreviews((p) => ({ ...p, [entry.id]: next.dataUrl }));
        } catch {
          if (!gone) setPreviews((p) => ({ ...p, [entry.id]: p[entry.id] ?? "none" }));
        }
      }
      if (!gone && liveMs !== null) timer = setTimeout(() => void pass(), liveMs);
    };
    void pass();
    return () => {
      gone = true;
      if (timer) clearTimeout(timer);
    };
  }, [api, list, liveMs]);

  // Keyboard: focus moves into the dialog, Escape closes, focus stays inside.
  useEffect(() => {
    const before = document.activeElement as HTMLElement | null;
    dialog.current?.querySelector<HTMLElement>("button, input:not(:disabled)")?.focus();
    return () => before?.focus();
  }, []);

  const onKeyDown = useCallback(
    (event: React.KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        onClose();
        return;
      }
      if (event.key !== "Tab" || !dialog.current) return;
      const focusable = [
        ...dialog.current.querySelectorAll<HTMLElement>("button:not(:disabled), input:not(:disabled)"),
      ];
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      if (!first || !last) return;
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        first.focus();
      }
    },
    [onClose],
  );

  // Up and Down jump a row. Left and Right keep the browser's own radio behaviour.
  const onArrow = useCallback((event: React.KeyboardEvent<HTMLInputElement>, id: string) => {
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    const inputs = [...(dialog.current?.querySelectorAll<HTMLInputElement>('input[name="capture-pick"]:not(:disabled)') ?? [])];
    const boxes = inputs.map((input) => {
      const rect = (input.closest("label") ?? input).getBoundingClientRect();
      return { id: input.value, left: rect.left, right: rect.right, top: rect.top, bottom: rect.bottom };
    });
    event.preventDefault();
    const target = nextVertical(boxes, id, event.key === "ArrowUp" ? "up" : "down");
    const input = inputs.find((i) => i.value === target);
    // Like a native radio group, moving also selects.
    if (input) {
      input.focus();
      input.click();
    }
  }, []);

  const noWindows = list !== null && list.windows.length === 0;

  return (
    <div className="fixed inset-0 z-10 flex items-center justify-center bg-black/50 p-4">
      <div
        ref={dialog}
        role="dialog"
        aria-modal="true"
        aria-labelledby="capture-title"
        onKeyDown={onKeyDown}
        className="flex max-h-full w-full max-w-4xl flex-col gap-4 overflow-hidden rounded-xl bg-surface p-4 shadow-[var(--shadow)]"
      >
        <div className="flex items-center justify-between gap-3">
          <h2 id="capture-title" className="text-lg font-semibold">
            {t("capture.title")}
          </h2>
          <button
            type="button"
            className="min-h-10 rounded-[10px] border border-border bg-surface-2 px-4"
            onClick={() => setRound((n) => n + 1)}
          >
            {t("capture.refresh")}
          </button>
        </div>

        <div className="flex min-h-0 flex-1 flex-col gap-4 overflow-y-auto">
          {error ? (
            <p role="alert" className="text-warn">
              {error.message} {error.suggestedFix}
            </p>
          ) : list === null ? (
            <p role="status" className="py-8 text-center text-text-muted">
              {t("capture.loading")}
            </p>
          ) : (
            <>
              <Group
                title={t("capture.screens")}
                entries={list.screens}
                previews={previews}
                selected={selected}
                onSelect={setSelected}
                onArrow={onArrow}
              />
              <Group
                title={t("capture.windows")}
                entries={list.windows}
                previews={previews}
                selected={selected}
                onSelect={setSelected}
                onArrow={onArrow}
              />
              {noWindows && <p className="text-text-muted">{t("capture.noWindows")}</p>}
            </>
          )}
        </div>

        <div className="flex flex-wrap items-center justify-between gap-3">
          <p className="text-text-muted">{t("capture.hint")}</p>
          <div className="flex gap-3">
            <button
              type="button"
              disabled={selected === null}
              onClick={() => {
                if (selected !== null) {
                  onAdd(selected);
                  onClose();
                }
              }}
              className="min-h-10 rounded-[10px] bg-primary px-4 text-on-primary disabled:opacity-50"
            >
              {t("capture.add")}
            </button>
            <button
              type="button"
              onClick={onClose}
              className="min-h-10 rounded-[10px] border border-border bg-surface-2 px-4"
            >
              {t("capture.close")}
            </button>
          </div>
        </div>
      </div>
    </div>
  );
}
