import type { Cents } from '../../types';

/**
 * Retail rounding (data-conventions §2, setting `pricing.retail_rounding` = NEAREST_5):
 * cents are dropped first (F13-AC-001: 607.5 → 607 → 605), then the last digit 0–3 → 0, 4–7 → 5,
 * 8–9 → next ten; prices up to Rs 10 unchanged. Integer arithmetic only.
 */
export function retailRound(cents: Cents): Cents {
  if (cents <= 1000) return cents;
  const rupees = Math.floor(cents / 100);
  const last = rupees % 10;
  const base = rupees - last;
  if (last <= 3) return base * 100;
  if (last <= 7) return (base + 5) * 100;
  return (base + 10) * 100;
}

/** Selling price from a cost and a margin on cost in basis points: round(cost × (1 + m)). */
export function priceFromMargin(cost: Cents, marginBp: number): Cents {
  return retailRound(Math.floor((cost * (10000 + marginBp) + 5000) / 10000));
}

/** Margin on cost in basis points, rounded half up. */
export function marginBpOf(cost: Cents, price: Cents): number {
  if (cost <= 0) return 0;
  return Math.floor(((price - cost) * 10000 * 2 + cost) / (2 * cost));
}
