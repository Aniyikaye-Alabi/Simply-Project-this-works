import { useEffect, useState } from "react";
import type { CaptureApi } from "../api/captureApi";
import { t } from "../i18n";

/** How often a captured window's picture is refreshed in the list and preview. */
const REFRESH_MS = 3000;

/**
 * A picture of a captured window or screen. It keeps the last picture it got, so a
 * minimised or closed window shows its last frame, not a blank (CAP-4).
 */
export function CapturePicture({
  api,
  source,
  alt,
  live = true,
  className = "h-full w-full object-contain",
}: {
  api: CaptureApi | null;
  source: string;
  alt: string;
  /** False when the window is gone: stop asking, keep the last picture. */
  live?: boolean;
  className?: string;
}) {
  const [picture, setPicture] = useState<string | null>(null);

  useEffect(() => {
    if (!api || !live) return;
    let gone = false;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const pull = () => {
      api.preview(source).then(
        (next) => {
          if (!gone) setPicture(next.dataUrl);
        },
        () => undefined,
      );
      if (!gone) timer = setTimeout(pull, REFRESH_MS);
    };
    pull();
    return () => {
      gone = true;
      if (timer) clearTimeout(timer);
    };
  }, [api, source, live]);

  return picture ? (
    <img src={picture} alt={alt} className={className} />
  ) : (
    <span className="px-1 text-center text-xs text-text-muted">{t("capture.noPreview")}</span>
  );
}
