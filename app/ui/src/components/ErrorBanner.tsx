import { t } from "../i18n";
import { useShowList } from "../state/showListStore";

/** Plain-language problems with a next step. Never raw error text. */
export function ErrorBanner() {
  const errors = useShowList((s) => s.errors);
  const dismiss = useShowList((s) => s.dismissErrors);
  if (errors.length === 0) return null;

  return (
    <div
      role="alert"
      className="flex items-start justify-between gap-3 rounded-xl border border-warn bg-surface p-3"
    >
      <div className="min-w-0">
        <p className="font-semibold text-warn">{t("error.title")}</p>
        <ul className="mt-1 flex flex-col gap-1">
          {errors.map((error, index) => (
            <li key={`${error.code}-${index}`}>
              {error.message} <span className="text-text-muted">{error.suggestedFix}</span>
            </li>
          ))}
        </ul>
      </div>
      <button type="button" onClick={dismiss} className="shrink-0 border border-border bg-surface-2 px-3">
        {t("error.dismiss")}
      </button>
    </div>
  );
}
