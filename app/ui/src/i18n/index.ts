import en from "./en.json";

export type StringKey = keyof typeof en;

/**
 * All user-facing copy goes through here (SET-6). English only for now.
 * `{name}` style placeholders are filled from `params`.
 */
export function t(key: StringKey, params?: Record<string, string | number>): string {
  const text: string = en[key];
  if (!params) return text;
  return text.replace(/\{(\w+)\}/g, (whole, name: string) =>
    name in params ? String(params[name]) : whole,
  );
}
