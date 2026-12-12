// Integer-only decimal parsing/formatting. No floating point anywhere (CLAUDE.md rule 4).

export type ParseFailure =
  'empty' | 'format' | 'too_many_decimals' | 'negative' | 'decimals_not_allowed';
export type ParseResult = { ok: true; value: number } | { ok: false; reason: ParseFailure };

export interface ScaledOptions {
  /** Maximum digits after the decimal point; also the scale of the result. */
  scale: number;
  allowNegative?: boolean;
  allowDecimals?: boolean;
  /** Text that may be stripped from the ends, e.g. 'Rs' or '%'. */
  prefix?: RegExp;
  suffix?: RegExp;
}

const GROUPED = /^\d{1,3}(,\d{3})+$/;
const PLAIN = /^\d+$/;

/** Parse "1,250.50" style text into an integer scaled by 10^scale. */
export function parseScaled(input: string, opts: ScaledOptions): ParseResult {
  let s = input.trim();
  if (opts.prefix) s = s.replace(opts.prefix, '').trim();
  if (opts.suffix) s = s.replace(opts.suffix, '').trim();
  if (s === '') return { ok: false, reason: 'empty' };

  let negative = false;
  if (s.startsWith('-')) {
    negative = true;
    s = s.slice(1).trim();
  }
  if (negative && !opts.allowNegative) return { ok: false, reason: 'negative' };

  const [intRaw = '', fracRaw, ...rest] = s.split('.');
  if (rest.length > 0) return { ok: false, reason: 'format' };
  const intOk = PLAIN.test(intRaw) || GROUPED.test(intRaw);
  const bareFraction = intRaw === '' && fracRaw !== undefined && fracRaw !== '';
  if (!intOk && !bareFraction) return { ok: false, reason: 'format' };
  if (fracRaw !== undefined && !/^\d*$/.test(fracRaw)) return { ok: false, reason: 'format' };
  if (fracRaw !== undefined && opts.allowDecimals === false && /[1-9]/.test(fracRaw)) {
    return { ok: false, reason: 'decimals_not_allowed' };
  }
  if (fracRaw !== undefined && fracRaw.length > opts.scale) {
    return { ok: false, reason: 'too_many_decimals' };
  }

  const intPart = intRaw.replace(/,/g, '') || '0';
  const frac = (fracRaw ?? '').padEnd(opts.scale, '0');
  const value = Number(intPart) * 10 ** opts.scale + Number(frac || '0');
  if (!Number.isSafeInteger(value)) return { ok: false, reason: 'format' };
  return { ok: true, value: negative ? -value : value };
}

/** Group digits with commas: 1234567 -> "1,234,567". */
export function groupDigits(digits: string): string {
  return digits.replace(/\B(?=(\d{3})+(?!\d))/g, ',');
}

/** Format an integer scaled by 10^scale. `fixed` keeps trailing zeros; otherwise they are dropped. */
export function formatScaled(value: number, scale: number, fixed: boolean): string {
  const neg = value < 0;
  const abs = Math.abs(value);
  const factor = 10 ** scale;
  const whole = Math.trunc(abs / factor);
  let frac = String(abs % factor).padStart(scale, '0');
  if (!fixed) frac = frac.replace(/0+$/, '');
  const text = groupDigits(String(whole)) + (frac ? `.${frac}` : '');
  return neg ? `-${text}` : text;
}
