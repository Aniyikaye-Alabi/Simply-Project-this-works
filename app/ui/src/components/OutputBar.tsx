import { useEffect, useState } from "react";
import { tauriOutputApi, type OutputApi, type OutputStatus } from "../api/outputApi";
import { insideApp, toErrorView } from "../api/showListApi";
import { t } from "../i18n";
import { useShowList } from "../state/showListStore";

const CHECK_EVERY_MS = 1000;

/** "Show on" status with one button to start or stop showing (OUT-1, CTL-4). */
export function OutputBar({ api = insideApp() ? tauriOutputApi : null }: { api?: OutputApi | null }) {
  const [status, setStatus] = useState<OutputStatus | null>(null);

  useEffect(() => {
    if (!api) return;
    let gone = false;
    const check = () => {
      api.status().then(
        (next) => {
          if (!gone) setStatus(next);
        },
        () => undefined,
      );
    };
    check();
    const timer = setInterval(check, CHECK_EVERY_MS);
    return () => {
      gone = true;
      clearInterval(timer);
    };
  }, [api]);

  if (!api || !status) return null;

  const fail = (error: unknown) => useShowList.setState({ errors: [toErrorView(error)] });
  const run = (action: () => Promise<OutputStatus>) => {
    action().then(setStatus, fail);
  };
  const selected = status.screens.find((screen) => screen.id === status.selectedId);
  const name = selected ? selected.name : null;
  const off = status.state === "off";

  return (
    <section
      aria-label={t("output.label")}
      className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-surface p-4 shadow-[var(--shadow)]"
    >
      <div className="flex flex-wrap items-center gap-3">
        <label className="flex items-center gap-2">
          <span className="text-text-muted">{t("output.label")}</span>
          <select
            className="min-h-10 rounded-[10px] border border-border bg-surface-2 px-3 text-base"
            value={status.selectedId ?? ""}
            onChange={(e) => run(() => api.choose(e.target.value))}
          >
            {status.selectedId === null && <option value="">{t("output.pick")}</option>}
            {status.screens.map((screen) => (
              <option key={screen.id} value={screen.id}>
                {t(screen.isThisScreen ? "output.thisScreen" : "output.screen", {
                  number: screen.number,
                  name: screen.name,
                  width: screen.width,
                  height: screen.height,
                })}
              </option>
            ))}
          </select>
        </label>
        <button
          type="button"
          className="min-h-10 rounded-[10px] border border-border bg-surface-2 px-4 text-base disabled:opacity-50"
          disabled={!off}
          onClick={() => {
            api.identify().catch(fail);
          }}
        >
          {t("output.identify")}
        </button>
        <p role="status">
          {status.state === "live" && (
            <strong className="text-live">{t("output.live", { name: name ?? "" })}</strong>
          )}
          {status.state === "paused" && (
            <strong className="text-warn">
              {t("output.paused")} {status.reason?.message} {status.reason?.suggestedFix}
            </strong>
          )}
        </p>
      </div>
      {off ? (
        <button
          type="button"
          className="min-h-10 rounded-[10px] bg-primary px-4 text-base text-on-primary disabled:opacity-50"
          disabled={status.selectedId === null}
          onClick={() => run(api.start)}
        >
          {t("output.start")}
        </button>
      ) : (
        <button
          type="button"
          className="min-h-10 rounded-[10px] border border-border bg-surface-2 px-4 text-base"
          onClick={() => run(api.stop)}
        >
          {t("output.stop")}
        </button>
      )}
      {off && status.screens.length < 2 && (
        <div className="flex w-full flex-col items-start gap-2 rounded-[10px] border border-border bg-surface-2 p-4">
          <h2 className="text-base font-semibold">{t("output.noProjector")}</h2>
          <p className="text-text-muted">{t("output.extendHint")}</p>
          <div className="flex flex-wrap items-center gap-3">
            <button
              type="button"
              className="min-h-10 rounded-[10px] bg-primary px-4 text-base text-on-primary"
              onClick={() => run(api.extendScreens)}
            >
              {t("output.extend")}
            </button>
            <button
              type="button"
              className="min-h-10 px-2 text-base underline"
              onClick={() => {
                api.openDisplaySettings().catch(fail);
              }}
            >
              {t("output.settings")}
            </button>
          </div>
        </div>
      )}
    </section>
  );
}
