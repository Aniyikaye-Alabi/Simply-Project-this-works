import { t } from "../i18n";
import type { RowBadge } from "../api/types";

/** The text badge on a row. Always words, so it never relies on colour alone. */
export function StatusBadge({ badge }: { badge: RowBadge }) {
  if (badge === "none") return null;
  if (badge === "onScreen") {
    return (
      <span className="rounded-full bg-primary px-2 py-0.5 text-xs font-bold tracking-wide text-on-primary">
        {t("badge.onScreen")}
      </span>
    );
  }
  if (badge === "nextInLine") {
    return (
      <span className="rounded-full border border-border px-2 py-0.5 text-xs text-text-muted">
        {t("badge.nextInLine")}
      </span>
    );
  }
  return (
    <span className="flex items-center gap-1 rounded-full border border-warn px-2 py-0.5 text-xs font-semibold text-warn">
      <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="2.5" aria-hidden="true">
        <path d="M12 3 2 21h20L12 3Z" />
        <path d="M12 10v5M12 18v.5" />
      </svg>
      {t("badge.notAvailable")}
    </span>
  );
}
