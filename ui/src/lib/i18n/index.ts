import en from './en.json';

export type Params = Record<string, string | number>;

const messages: Record<string, string> = en;

/** Translate a key; `{name}` placeholders are replaced from params. Unknown keys render as the key. */
export function t(key: string, params?: Params): string {
  const msg = messages[key];
  if (msg === undefined) {
    if (import.meta.env.DEV) console.warn(`[i18n] missing key: ${key}`);
    return key;
  }
  if (!params) return msg;
  return msg.replace(/\{(\w+)\}/g, (_m, name: string) =>
    name in params ? String(params[name]) : `{${name}}`,
  );
}
