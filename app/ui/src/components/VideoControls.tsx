import type { Playback, PlaybackPatch } from "../api/types";
import { t } from "../i18n";

const SKIP_SECONDS = 10;

interface Props {
  name: string;
  playback: Playback;
  onChange: (patch: PlaybackPatch) => void;
  onSkip: (seconds: number) => void;
}

const buttonClass = (on: boolean) =>
  `flex h-10 w-10 shrink-0 items-center justify-center rounded-[10px] border ${
    on ? "border-primary bg-primary-soft text-text" : "border-border bg-surface-2 text-text-muted"
  }`;

function Icon({ children }: { children: React.ReactNode }) {
  return (
    <svg
      viewBox="0 0 24 24"
      width="20"
      height="20"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      {children}
    </svg>
  );
}

/** Play or pause, jump, loop, mute and volume for one video row (SL-8). */
export function VideoControls({ name, playback, onChange, onSkip }: Props) {
  return (
    <div role="group" aria-label={t("video.controls", { name })} className="flex flex-wrap items-center gap-1">
      <button
        type="button"
        className={buttonClass(false)}
        aria-label={t("video.back", { name, seconds: SKIP_SECONDS })}
        title={t("video.back", { name, seconds: SKIP_SECONDS })}
        onClick={() => onSkip(-SKIP_SECONDS)}
      >
        <Icon>
          <path d="M11 17 6 12l5-5M18 17l-5-5 5-5" />
        </Icon>
      </button>
      <button
        type="button"
        className={buttonClass(playback.paused)}
        aria-pressed={playback.paused}
        aria-label={playback.paused ? t("video.play", { name }) : t("video.pause", { name })}
        title={playback.paused ? t("video.playTip") : t("video.pauseTip")}
        onClick={() => onChange({ paused: !playback.paused })}
      >
        <Icon>{playback.paused ? <path d="M8 5v14l11-7Z" /> : <path d="M9 5v14M15 5v14" />}</Icon>
      </button>
      <button
        type="button"
        className={buttonClass(false)}
        aria-label={t("video.forward", { name, seconds: SKIP_SECONDS })}
        title={t("video.forward", { name, seconds: SKIP_SECONDS })}
        onClick={() => onSkip(SKIP_SECONDS)}
      >
        <Icon>
          <path d="m13 17 5-5-5-5M6 17l5-5-5-5" />
        </Icon>
      </button>
      <button
        type="button"
        className={buttonClass(playback.looped)}
        aria-pressed={playback.looped}
        aria-label={t("video.loop", { name })}
        title={t("video.loopTip")}
        onClick={() => onChange({ looped: !playback.looped })}
      >
        <Icon>
          <path d="M17 2l4 4-4 4M3 11V9a3 3 0 0 1 3-3h15M7 22l-4-4 4-4M21 13v2a3 3 0 0 1-3 3H3" />
        </Icon>
      </button>
      <button
        type="button"
        className={buttonClass(playback.muted)}
        aria-pressed={playback.muted}
        aria-label={t("video.mute", { name })}
        title={t("video.muteTip")}
        onClick={() => onChange({ muted: !playback.muted })}
      >
        <Icon>
          <path d="M11 5 6 9H3v6h3l5 4Z" />
          {playback.muted ? <path d="m16 9 5 6M21 9l-5 6" /> : <path d="M16 9a4 4 0 0 1 0 6M19 6a8 8 0 0 1 0 12" />}
        </Icon>
      </button>
      <input
        type="range"
        min={0}
        max={100}
        step={5}
        value={playback.volume}
        disabled={playback.muted}
        aria-label={t("video.volume", { name })}
        className="h-10 w-24 accent-[var(--primary)]"
        onChange={(event) => onChange({ volume: Number(event.target.value) })}
      />
    </div>
  );
}
