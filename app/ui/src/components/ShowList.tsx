import {
  DndContext,
  KeyboardSensor,
  PointerSensor,
  closestCenter,
  useSensor,
  useSensors,
  type Announcements,
  type DragEndEvent,
} from "@dnd-kit/core";
import { SortableContext, sortableKeyboardCoordinates, verticalListSortingStrategy } from "@dnd-kit/sortable";
import { useCallback, useEffect, useState } from "react";
import { tauriCaptureApi, type CaptureApi } from "../api/captureApi";
import { insideApp, toErrorView } from "../api/showListApi";
import type { RowView } from "../api/types";
import { useFileDrop } from "../hooks/useFileDrop";
import { t } from "../i18n";
import { useShowList } from "../state/showListStore";
import { CapturePicker } from "./CapturePicker";
import { ShowListRow } from "./ShowListRow";

/**
 * Where a drop lands. Returns null when nothing should move. The list only changes on
 * drop, never while dragging (SL-4, AGENTS.md section 3 invariant 4).
 */
/** A closed or minimised window must show on its row within about a second (A4, CAP-4). */
const POLL_EVERY_MS = 1000;

export function dropTarget(
  rows: readonly RowView[],
  activeId: number | string,
  overId: number | string | undefined,
): { from: number; to: number } | null {
  if (overId === undefined || activeId === overId) return null;
  const from = rows.findIndex((r) => r.id === activeId);
  const to = rows.findIndex((r) => r.id === overId);
  if (from < 0 || to < 0 || from === to) return null;
  return { from, to };
}

function announcements(rows: readonly RowView[]): Announcements {
  const info = (id: number | string) => {
    const index = rows.findIndex((r) => r.id === id);
    return {
      name: rows[index]?.name ?? "",
      position: index + 1,
      total: rows.length,
    };
  };
  return {
    onDragStart: ({ active }) => t("dnd.pickedUp", info(active.id)),
    onDragOver: ({ active, over }) => (over ? t("dnd.movedOver", { ...info(active.id), position: info(over.id).position }) : undefined),
    onDragEnd: ({ active, over }) =>
      t("dnd.dropped", { ...info(active.id), position: info(over?.id ?? active.id).position }),
    onDragCancel: ({ active }) => t("dnd.cancelled", info(active.id)),
  };
}

export function ShowList({
  capture = insideApp() ? tauriCaptureApi : null,
  pollMs = POLL_EVERY_MS,
}: {
  capture?: CaptureApi | null;
  /** How often to re-check windows and screens in the list. */
  pollMs?: number;
}) {
  const [picking, setPicking] = useState(false);
  const view = useShowList((s) => s.view);
  const load = useShowList((s) => s.load);
  const addPaths = useShowList((s) => s.addPaths);
  const addWithPicker = useShowList((s) => s.addWithPicker);
  const setVisible = useShowList((s) => s.setVisible);
  const commitMove = useShowList((s) => s.commitMove);
  const remove = useShowList((s) => s.remove);
  const setVideo = useShowList((s) => s.setVideo);
  const skipVideo = useShowList((s) => s.skipVideo);
  const poll = useShowList((s) => s.poll);
  const hasCaptures = useShowList((s) => s.view?.rows.some((r) => r.kind === "capture") ?? false);

  useEffect(() => {
    void load();
  }, [load]);

  // Windows can close at any moment, so the list re-reads itself while it has any.
  useEffect(() => {
    if (!hasCaptures) return;
    const timer = setInterval(() => void poll(), pollMs);
    return () => clearInterval(timer);
  }, [hasCaptures, poll, pollMs]);

  const onDrop = useCallback((paths: string[]) => void addPaths(paths), [addPaths]);
  const dropping = useFileDrop(onDrop);

  const sensors = useSensors(
    useSensor(PointerSensor, { activationConstraint: { distance: 4 } }),
    useSensor(KeyboardSensor, { coordinateGetter: sortableKeyboardCoordinates }),
  );

  const rows = view?.rows ?? [];

  function onDragEnd(event: DragEndEvent) {
    const target = dropTarget(rows, event.active.id, event.over?.id);
    if (target) void commitMove(target.from, target.to);
  }

  return (
    <section
      aria-labelledby="show-list-title"
      className={`flex min-h-0 flex-1 flex-col gap-3 rounded-xl bg-surface p-4 shadow-[var(--shadow)] ${
        dropping ? "outline-2 outline-dashed outline-primary" : ""
      }`}
    >
      <div className="flex items-center justify-between gap-3">
        <h2 id="show-list-title" className="text-lg font-semibold">
          {t("list.title")}
        </h2>
        <div className="flex flex-wrap items-center gap-2">
          {capture && (
            <button
              type="button"
              onClick={() => setPicking(true)}
              className="border border-border bg-surface-2 px-4"
            >
              {t("capture.open")}
            </button>
          )}
          <button
            type="button"
            onClick={() => void addWithPicker()}
            aria-label={t("list.addHint")}
            className="bg-primary px-4 font-semibold text-on-primary"
          >
            {t("list.add")}
          </button>
        </div>
      </div>
      {capture && picking && (
        <CapturePicker
          api={capture}
          onClose={() => setPicking(false)}
          onAdd={(id) => {
            capture.add(id).then(
              (result) => useShowList.setState({ view: result.view, errors: result.errors }),
              (error: unknown) => useShowList.setState({ errors: [toErrorView(error)] }),
            );
          }}
        />
      )}

      {view === null ? (
        <p role="status" className="py-8 text-center text-text-muted">
          {t("list.loading")}
        </p>
      ) : rows.length === 0 ? (
        <div className="flex flex-1 flex-col items-center justify-center gap-2 rounded-xl border-2 border-dashed border-border p-8 text-center">
          <p className="text-lg font-medium">{dropping ? t("list.dropping") : t("list.empty")}</p>
          <p className="text-text-muted">{t("list.emptyDetail")}</p>
        </div>
      ) : (
        <>
          <p className="text-text-muted">{t("list.count", { count: rows.length })}</p>
          <DndContext
            sensors={sensors}
            collisionDetection={closestCenter}
            onDragEnd={onDragEnd}
            accessibility={{
              announcements: announcements(rows),
              screenReaderInstructions: { draggable: t("dnd.instructions") },
            }}
          >
            <SortableContext items={rows.map((r) => r.id)} strategy={verticalListSortingStrategy}>
              <ul className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto">
                {rows.map((row) => (
                  <ShowListRow
                    key={row.id}
                    row={row}
                    capture={capture}
                    onToggleEye={() => void setVisible(row.id, !row.visible)}
                    onRemove={() => void remove(row.id)}
                    onVideo={(patch) => void setVideo(row.id, patch)}
                    onSkip={(seconds) => void skipVideo(row.id, seconds)}
                  />
                ))}
              </ul>
            </SortableContext>
          </DndContext>
        </>
      )}
    </section>
  );
}
