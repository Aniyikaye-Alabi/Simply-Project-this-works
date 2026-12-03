import { useState } from "react";
import { fileSrc } from "../api/showListApi";
import { t } from "../i18n";
import { useShowList } from "../state/showListStore";

/** What the audience sees right now, and its name (SL-7). Rust decides which item. */
export function PreviewPane() {
  const view = useShowList((s) => s.view);
  const current = view?.rows.find((r) => r.id === view.onScreen) ?? null;
  const src = current ? fileSrc(current.path) : "";
  const [failedSrc, setFailedSrc] = useState("");

  return (
    <section
      aria-labelledby="preview-title"
      className="flex flex-col gap-3 rounded-xl bg-surface p-4 shadow-[var(--shadow)]"
    >
      <h2 id="preview-title" className="text-lg font-semibold">
        {t("preview.title")}
      </h2>
      <div className="flex aspect-video items-center justify-center overflow-hidden rounded-xl bg-black">
        {current && src && src !== failedSrc ? (
          <img
            src={src}
            alt={t("preview.alt", { name: current.name })}
            className="h-full w-full object-contain"
            onError={() => setFailedSrc(src)}
          />
        ) : (
          <p className="max-w-xs p-4 text-center text-sm text-white/80">{t("preview.standby")}</p>
        )}
      </div>
      <p role="status" className="min-h-6 text-text-muted">
        {current ? t("preview.showing", { name: current.name }) : t("preview.standby")}
      </p>
    </section>
  );
}
