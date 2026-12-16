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

  const run = (action: () => Promise<OutputStatus>) => {
    action().then(setStatus, (error: unknown) => useShowList.setState({ errors: [toErrorView(error)] }));
  };
  const name = status.screenName;
  const off = status.state === "off";

  return (
    <section
      aria-label={t("output.label")}
      className="flex flex-wrap items-center justify-between gap-3 rounded-xl bg-surface p-4 shadow-[var(--shadow)]"
    >
      <p role="status">
        {off && name === null && t("output.noProjector")}
        {off && name !== null && t("output.ready", { name })}
        {status.state === "live" && (
          <strong className="text-live">{t("output.live", { name: name ?? "" })}</strong>
        )}
        {status.state === "paused" && (
          <strong className="text-warn">
            {t("output.paused")} {status.reason?.message} {status.reason?.suggestedFix}
          </strong>
        )}
      </p>
      {off ? (
        <button
          type="button"
          className="min-h-10 rounded-[10px] bg-primary px-4 text-base text-on-primary disabled:opacity-50"
          disabled={name === null}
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
    </section>
  );
}
