import { formatScaled, parseScaled, type ParseResult } from './decimal';

/** Percent is integer basis points: 12.5 % = 1250. */
export type Bp = number;

export function formatPct(bp: Bp): string {
  return `${formatScaled(bp, 2, false)}%`;
}

/** `12.5` or `12.5%` -> 1250. At most 2 decimals. */
export function parsePct(input: string, opts: { allowNegative?: boolean } = {}): ParseResult {
  return parseScaled(input, { scale: 2, allowNegative: opts.allowNegative, suffix: /\s*%$/ });
}
