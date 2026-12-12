/** Business dates are `YYYY-MM-DD` strings; display is `dd-mm-yyyy` (NFR-LOC-002). */
export type Ymd = string;
export type Iso = string;

export type DateParseResult =
  { ok: true; value: Ymd } | { ok: false; reason: 'empty' | 'format' | 'invalid' };

const pad = (n: number, w = 2): string => String(n).padStart(w, '0');

export function isValidYmd(ymd: string): boolean {
  const m = /^(\d{4})-(\d{2})-(\d{2})$/.exec(ymd);
  if (!m) return false;
  const [y, mo, d] = [Number(m[1]), Number(m[2]), Number(m[3])];
  const dt = new Date(Date.UTC(y, mo - 1, d));
  return dt.getUTCFullYear() === y && dt.getUTCMonth() === mo - 1 && dt.getUTCDate() === d;
}

function fromParts(y: number, mo: number, d: number): DateParseResult {
  const ymd = `${pad(y, 4)}-${pad(mo)}-${pad(d)}`;
  return isValidYmd(ymd) ? { ok: true, value: ymd } : { ok: false, reason: 'invalid' };
}

function utcParts(ymd: Ymd): [number, number, number] {
  const [y = 0, m = 1, d = 1] = ymd.split('-').map(Number);
  return [y, m, d];
}

export function addDays(ymd: Ymd, days: number): Ymd {
  const [y, m, d] = utcParts(ymd);
  const dt = new Date(Date.UTC(y, m - 1, d + days));
  return `${pad(dt.getUTCFullYear(), 4)}-${pad(dt.getUTCMonth() + 1)}-${pad(dt.getUTCDate())}`;
}

export function daysBetween(from: Ymd, to: Ymd): number {
  const ms = (s: Ymd): number => {
    const [y, m, d] = utcParts(s);
    return Date.UTC(y, m - 1, d);
  };
  return Math.round((ms(to) - ms(from)) / 86_400_000);
}

/** `2026-12-05` -> `05-12-2026`. Returns '' for empty input. */
export function formatDate(ymd: Ymd | null | undefined): string {
  if (!ymd) return '';
  const [y, m, d] = ymd.split('-');
  return `${d}-${m}-${y}`;
}

/** Accepts `ddmmyy`, `ddmmyyyy`, `dd-mm-yy`, `dd-mm-yyyy`, `t`, `+n`, `-n`. `today` is the business date. */
export function parseDateInput(input: string, today: Ymd): DateParseResult {
  const s = input.trim().toLowerCase();
  if (s === '') return { ok: false, reason: 'empty' };
  if (s === 't') return { ok: true, value: today };
  const rel = /^([+-])(\d{1,4})$/.exec(s);
  if (rel) return { ok: true, value: addDays(today, (rel[1] === '-' ? -1 : 1) * Number(rel[2])) };

  const m =
    /^(\d{1,2})[-/.](\d{1,2})[-/.](\d{2}|\d{4})$/.exec(s) ??
    /^(\d{2})(\d{2})(\d{2}|\d{4})$/.exec(s);
  if (!m) return { ok: false, reason: 'format' };
  const yearText = m[3] ?? '';
  const year = yearText.length === 2 ? 2000 + Number(yearText) : Number(yearText);
  return fromParts(year, Number(m[2]), Number(m[1]));
}

/** UTC timestamp shown in Asia/Colombo as `dd-mm-yyyy HH:mm` (NFR-LOC-003). */
export function formatTimestamp(iso: Iso): string {
  const parts = new Intl.DateTimeFormat('en-GB', {
    timeZone: 'Asia/Colombo',
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
    hour: '2-digit',
    minute: '2-digit',
    hour12: false,
  }).formatToParts(new Date(iso));
  const get = (t: string): string => parts.find((p) => p.type === t)?.value ?? '';
  return `${get('day')}-${get('month')}-${get('year')} ${get('hour')}:${get('minute')}`;
}

/** Current date in Asia/Colombo as Ymd (only used to anchor the demo business date). */
export function todayColombo(now: Date = new Date()): Ymd {
  return new Intl.DateTimeFormat('en-CA', {
    timeZone: 'Asia/Colombo',
    year: 'numeric',
    month: '2-digit',
    day: '2-digit',
  }).format(now);
}
