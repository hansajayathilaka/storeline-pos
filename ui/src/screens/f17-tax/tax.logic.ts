// Pure helpers for the F17 tax screens (settings, codes and rates, reports and the settlement
// voucher). The rules live in Rust (F17-FR-001..009, F17 §8); these shape the form input, read the
// rate in force and pick the message to show. Rates are basis points (1800 = 18.00 %); money is cents.
import type { TaxRate } from '../../lib/api/contract/tax';
import { decodeBookChoice } from '../f16-ledger/ledger.logic';

/** The tax code kinds the backend knows (F17-FR-002). */
export const TAX_KINDS = [
  'STANDARD',
  'ZERO_RATED',
  'EXEMPT',
  'OUT_OF_SCOPE',
  'TURNOVER_LEVY',
] as const;
export type TaxKindCode = (typeof TAX_KINDS)[number];

/** Kinds that carry a rate. An exempt or out-of-scope code has none (its rates are refused). */
export function kindTakesRate(kind: string): boolean {
  return kind === 'STANDARD' || kind === 'ZERO_RATED' || kind === 'TURNOVER_LEVY';
}

/** The rate in force on `date` (the latest rate dated on or before it), in basis points, or null. */
export function rateInForce(rates: readonly TaxRate[], date: string): number | null {
  let found: TaxRate | null = null;
  for (const r of rates) {
    if (r.effective_from <= date && (found === null || r.effective_from >= found.effective_from)) {
      found = r;
    }
  }
  return found ? found.rate_bp : null;
}

/** Basis points as a percent with two decimals: 1850 → "18.50". */
export function formatRate(bp: number): string {
  return (bp / 100).toFixed(2);
}

/**
 * Reads a percent typed by the user ("18", "18.5", "0") into basis points. Returns null when the
 * text is not a number from 0 to 100 with at most two decimals.
 */
export function percentToBasisPoints(text: string): number | null {
  const s = text.trim();
  if (!/^\d{1,3}(\.\d{1,2})?$/.test(s)) return null;
  const bp = Math.round(Number(s) * 100);
  return bp >= 0 && bp <= 10_000 ? bp : null;
}

/** The first day of the month after `today` (YYYY-MM-DD): the default date tax switches on. */
export function firstOfNextMonth(today: string): string {
  const year = Number(today.slice(0, 4));
  const month = Number(today.slice(5, 7));
  const next = month === 12 ? { y: year + 1, m: 1 } : { y: year, m: month + 1 };
  return `${next.y}-${String(next.m).padStart(2, '0')}-01`;
}

/** The first day of the month of `today` (YYYY-MM-DD), the default start of a tax report. */
export function monthStart(today: string): string {
  return `${today.slice(0, 8)}01`;
}

/** A settlement pays or receives its difference through one cash or bank account (F17 §8). */
export function settlementAccount(
  side: string,
): { cash_account_id?: number; bank_account_id?: number } | null {
  const choice = decodeBookChoice(side);
  if (!choice) return null;
  return choice.kind === 'CASH' ? { cash_account_id: choice.id } : { bank_account_id: choice.id };
}

export interface TaxCodeForm {
  code: string;
  name: string;
  kind: string;
  outputAccountId: string;
  inputAccountId: string;
  recoverable: boolean;
  active: boolean;
}

export function emptyTaxCodeForm(): TaxCodeForm {
  return {
    code: '',
    name: '',
    kind: 'STANDARD',
    outputAccountId: '',
    inputAccountId: '',
    recoverable: true,
    active: true,
  };
}

/** The first problem with a tax code form, as an i18n key, or null. */
export function checkTaxCodeForm(f: TaxCodeForm, creating: boolean): string | null {
  if (creating) {
    const code = f.code.trim();
    if (code === '' || code.length > 12) return 'tax.error.code';
    if (!(TAX_KINDS as readonly string[]).includes(f.kind)) return 'tax.error.kind';
  }
  if (f.name.trim() === '' || f.name.trim().length > 60) return 'tax.error.name';
  return null;
}

/** The i18n key for a tax kind's label. */
export function kindLabelKey(kind: string): string {
  return `tax.kind.${kind.toLowerCase()}`;
}

/** Whether a settings change can be sent: the price basis and the invoice mode are fixed words. */
export function settingsValid(priceBasis: string, invoiceMode: string): boolean {
  return (
    ['INCLUSIVE', 'EXCLUSIVE'].includes(priceBasis) && ['ALL', 'ON_REQUEST'].includes(invoiceMode)
  );
}
