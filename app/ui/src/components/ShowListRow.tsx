import { useState } from "react";
import { useSortable } from "@dnd-kit/sortable";
import { CSS } from "@dnd-kit/utilities";
import type { CaptureApi } from "../api/captureApi";
import { fileSrc } from "../api/showListApi";
import type { PlaybackPatch, RowView } from "../api/types";
import { t } from "../i18n";
import { CapturePicture } from "./CapturePicture";
import { EyeButton } from "./EyeButton";
import { StatusBadge } from "./StatusBadge";
import { VideoControls } from "./VideoControls";

interface Props {
  row: RowView;
  onToggleEye: () => void;
  onRemove: () => void;
  /** Pause, loop, mute or change the volume of a video row. */
  onVideo?: (patch: PlaybackPatch) => void;
  /** Jump a video forward or back, in seconds. */
  onSkip?: (seconds: number) => void;
  /** Draws a captured window's picture. `null` outside the app. */
  capture?: CaptureApi | null;
}

export function ShowListRow({ row, onToggleEye, onRemove, onVideo, onSkip, capture = null }: Props) {
  const { attributes, listeners, setNodeRef, setActivatorNodeRef, transform, transition, isDragging } =
    useSortable({ id: row.id });
  const [thumbFailed, setThumbFailed] = useState(false);
  const src = fileSrc(row.path);

  return (
    <li
      ref={setNodeRef}
      style={{ transform: CSS.Transform.toString(transform), transition }}
      className={`flex items-center gap-3 rounded-xl border p-2 ${
        row.badge === "onScreen" ? "border-primary bg-primary-soft" : "border-border bg-surface-2"
      } ${isDragging ? "relative z-10 opacity-80 shadow-lg" : ""}`}
    >
      <button
        type="button"
        ref={setActivatorNodeRef}
        {...attributes}
        {...listeners}
        aria-label={t("row.drag", { name: row.name })}
        className="flex h-10 w-10 shrink-0 cursor-grab touch-none items-center justify-center text-text-muted"
      >
        <svg viewBox="0 0 24 24" width="20" height="20" fill="currentColor" aria-hidden="true">
          <circle cx="9" cy="6" r="1.6" />
          <circle cx="15" cy="6" r="1.6" />
          <circle cx="9" cy="12" r="1.6" />
          <circle cx="15" cy="12" r="1.6" />
          <circle cx="9" cy="18" r="1.6" />
          <circle cx="15" cy="18" r="1.6" />
        </svg>
      </button>

      <div className="flex h-12 w-16 shrink-0 items-center justify-center overflow-hidden rounded-[10px] bg-surface text-center text-xs text-text-muted">
        {row.kind === "capture" ? (
          <CapturePicture
            api={capture}
            source={row.source}
            alt={t("row.captureAlt", { name: row.name })}
            live={row.state === "ready" && !row.minimised}
            className="h-full w-full object-cover"
          />
        ) : row.kind === "video" && src ? (
          <video
            src={`${src}#t=0.1`}
            aria-label={t("row.videoAlt", { name: row.name })}
            preload="metadata"
            muted
            className="h-full w-full object-cover"
          />
        ) : src && !thumbFailed ? (
          <img
            src={src}
            alt=""
            loading="lazy"
            decoding="async"
            className="h-full w-full object-cover"
            onError={() => setThumbFailed(true)}
          />
        ) : (
          t("row.thumbMissing")
        )}
      </div>

      <div className="flex min-w-0 flex-1 flex-col items-start gap-1">
        <span className="max-w-full truncate font-medium">{row.name}</span>
        <StatusBadge badge={row.badge} />
        {row.playback && onVideo && onSkip && (
          <VideoControls name={row.name} playback={row.playback} onChange={onVideo} onSkip={onSkip} />
        )}
        {row.minimised && (
          <span className="rounded-full border border-border px-2 py-0.5 text-xs text-text-muted">
            {t("badge.minimised")}
          </span>
        )}
      </div>

      <EyeButton name={row.name} visible={row.visible} onToggle={onToggleEye} />
      <button
        type="button"
        onClick={onRemove}
        aria-label={t("row.remove", { name: row.name })}
        className="flex h-10 w-10 shrink-0 items-center justify-center text-text-muted"
      >
        <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" aria-hidden="true">
          <path d="M6 6l12 12M18 6 6 18" />
        </svg>
      </button>
    </li>
  );
}
