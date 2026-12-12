import { formatScaled, parseScaled, type ParseResult } from './decimal';

/** Money is integer cents (data-conventions §1). */
export type Cents = number;

/** `1,234.50` — bare, for grid columns whose header says Rs. */
export function formatAmount(cents: Cents): string {
  return formatScaled(cents, 2, true);
}

/** `Rs 1,234.50`; negatives `-Rs 1,234.50` (NFR-LOC-001). */
export function formatMoney(cents: Cents): string {
  const text = formatScaled(Math.abs(cents), 2, true);
  return cents < 0 ? `-Rs ${text}` : `Rs ${text}`;
}

/** Accepts `1250`, `1,250`, `1250.5`, `1,250.50`, optionally prefixed `Rs`. At most 2 decimals. */
export function parseMoney(input: string, opts: { allowNegative?: boolean } = {}): ParseResult {
  return parseScaled(input, { scale: 2, allowNegative: opts.allowNegative, prefix: /^rs\.?\s*/i });
}
