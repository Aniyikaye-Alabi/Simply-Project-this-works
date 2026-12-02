import { t } from "../i18n";

interface Props {
  name: string;
  visible: boolean;
  onToggle: () => void;
}

/** Open eye = shown, slashed eye = hidden. The shape changes, never colour alone. */
export function EyeButton({ name, visible, onToggle }: Props) {
  return (
    <button
      type="button"
      onClick={onToggle}
      aria-pressed={visible}
      aria-label={visible ? t("row.eyeHide", { name }) : t("row.eyeShow", { name })}
      title={t("row.eyeTooltip")}
      className={`flex h-10 w-10 shrink-0 items-center justify-center border ${
        visible
          ? "border-primary bg-primary text-on-primary"
          : "border-border bg-surface-2 text-text-muted"
      }`}
    >
      <svg
        viewBox="0 0 24 24"
        width="28"
        height="28"
        fill="none"
        stroke="currentColor"
        strokeWidth="2"
        strokeLinecap="round"
        strokeLinejoin="round"
        aria-hidden="true"
      >
        <path d="M2 12s3.5-7 10-7 10 7 10 7-3.5 7-10 7S2 12 2 12Z" />
        <circle cx="12" cy="12" r="3" />
        {!visible && <path d="M4 4l16 16" />}
      </svg>
    </button>
  );
}
