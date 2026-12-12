/** Pure key helpers: normalising events and formatting labels. No state. */

export interface KeyLike {
  key: string;
  code?: string;
  ctrlKey?: boolean;
  altKey?: boolean;
  shiftKey?: boolean;
  metaKey?: boolean;
}

const NAMED: Record<string, string> = {
  escape: 'escape',
  esc: 'escape',
  enter: 'enter',
  return: 'enter',
  tab: 'tab',
  ' ': 'space',
  space: 'space',
  spacebar: 'space',
  arrowup: 'arrowup',
  arrowdown: 'arrowdown',
  arrowleft: 'arrowleft',
  arrowright: 'arrowright',
  up: 'arrowup',
  down: 'arrowdown',
  left: 'arrowleft',
  right: 'arrowright',
  home: 'home',
  end: 'end',
  pageup: 'pageup',
  pagedown: 'pagedown',
  insert: 'insert',
  ins: 'insert',
  delete: 'delete',
  del: 'delete',
  backspace: 'backspace',
};

const CODE_PUNCT: Record<string, string> = { Period: '.', Comma: ',', Slash: '/', Backslash: '\\' };

function baseKey(e: KeyLike): string {
  const code = e.code ?? '';
  // Prefer the physical key for letters and digits so Alt+letter works on any layout (and with AltGr/Option).
  if (/^Key[A-Z]$/.test(code)) return code.slice(3).toLowerCase();
  if (/^Digit[0-9]$/.test(code)) return code.slice(5);
  const punct = CODE_PUNCT[code];
  if (punct) return punct;
  const k = e.key.toLowerCase();
  return NAMED[k] ?? k;
}

/** `ctrl+alt+shift+<base>`; Meta counts as Ctrl. */
export function normalizeEvent(e: KeyLike): string {
  const mods: string[] = [];
  if (e.ctrlKey || e.metaKey) mods.push('ctrl');
  if (e.altKey) mods.push('alt');
  if (e.shiftKey) mods.push('shift');
  return [...mods, baseKey(e)].join('+');
}

/** Canonicalise a spec such as `Ctrl+Shift+F`, `Esc`, `alt+.`. */
export function canonicalKey(spec: string): string {
  const parts = spec.split(/\+(?!$)/).map((p) => p.trim());
  const base = (parts.pop() ?? '').toLowerCase();
  const mods = new Set(parts.map((p) => p.toLowerCase()));
  const out: string[] = [];
  if (mods.has('ctrl') || mods.has('cmd') || mods.has('meta')) out.push('ctrl');
  if (mods.has('alt')) out.push('alt');
  if (mods.has('shift')) out.push('shift');
  out.push(NAMED[base] ?? base);
  return out.join('+');
}

/** Keys that insert or delete text: ignored while a text field has focus. */
export function isTextKey(norm: string): boolean {
  const parts = norm.split('+');
  const base = parts[parts.length - 1] ?? '';
  const hasCtrlAlt = parts.includes('ctrl') || parts.includes('alt');
  if (hasCtrlAlt) return false;
  return base.length === 1 || base === 'space' || base === 'backspace' || base === 'delete';
}

const NAV_KEYS = new Set([
  'arrowup',
  'arrowdown',
  'arrowleft',
  'arrowright',
  'home',
  'end',
  'pageup',
  'pagedown',
  'enter',
  'tab',
]);

/** Keys a focused text field uses for itself; bindings must opt in with `allowInInput`. */
export function isNavKey(norm: string): boolean {
  const parts = norm.split('+');
  const base = parts[parts.length - 1] ?? '';
  const hasCtrlAlt = parts.includes('ctrl') || parts.includes('alt');
  return !hasCtrlAlt && NAV_KEYS.has(base);
}

const LABELS: Record<string, string> = {
  escape: 'Esc',
  enter: 'Enter',
  tab: 'Tab',
  space: 'Space',
  arrowup: '↑',
  arrowdown: '↓',
  arrowleft: '←',
  arrowright: '→',
  pageup: 'PgUp',
  pagedown: 'PgDn',
  insert: 'Ins',
  delete: 'Del',
  backspace: 'Bksp',
  home: 'Home',
  end: 'End',
};

export function formatKey(spec: string): string {
  return canonicalKey(spec)
    .split('+')
    .map((p) => {
      if (LABELS[p]) return LABELS[p];
      if (/^f\d{1,2}$/.test(p)) return p.toUpperCase();
      if (p.length === 1) return p.toUpperCase();
      return p.charAt(0).toUpperCase() + p.slice(1);
    })
    .join('+');
}

/** Keys the browser would act on if nobody handled them. They are always swallowed (F5 must not reload). */
export const BROWSER_GUARDED = new Set([
  'f1',
  'f3',
  'f5',
  'f6',
  'f7',
  'f10',
  'ctrl+s',
  'ctrl+p',
  'ctrl+d',
  'ctrl+f',
  'ctrl+g',
  'ctrl+h',
  'ctrl+u',
  'ctrl+o',
]);
