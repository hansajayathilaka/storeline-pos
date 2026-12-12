import { formatScaled, parseScaled, type ParseResult } from './decimal';

/** Quantity is integer thousandths (data-conventions §1). */
export type Milli = number;

/** Trailing zeros are dropped: 2000 -> "2", 1500 -> "1.5". */
export function formatQty(milli: Milli): string {
  return formatScaled(milli, 3, false);
}

export function parseQty(
  input: string,
  opts: { allowDecimals?: boolean; allowNegative?: boolean } = {},
): ParseResult {
  return parseScaled(input, {
    scale: 3,
    allowDecimals: opts.allowDecimals ?? true,
    allowNegative: opts.allowNegative,
  });
}
