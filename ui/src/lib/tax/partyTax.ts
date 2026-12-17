// F17-FR-001/002/004: the tax fields on items and parties. They show only while tax is on (the
// switch is `tax_settings_get`); a user without settings.view sees none. The codes come from
// `tax_codes_list`. Pure functions only, so the rules are testable without the screens.
import type { TaxCode, TaxStatus } from '../api/types';

/** The kinds a line can carry. A turnover levy is calculated on turnover, not per line. */
export const LINE_TAX_KINDS: readonly string[] = [
  'STANDARD',
  'ZERO_RATED',
  'EXEMPT',
  'OUT_OF_SCOPE',
];

/** The tax statuses of a party (F17-FR-004), in the order the selects show them. */
export const TAX_STATUSES: readonly TaxStatus[] = ['REGISTERED', 'UNREGISTERED', 'EXEMPT'];

/**
 * The codes an item's default tax code can take: the active line codes, plus the item's current
 * code even when it is inactive (so the select can still show it).
 */
export function lineTaxCodeChoices(codes: readonly TaxCode[], current: number | null): TaxCode[] {
  return codes.filter((c) => c.id === current || (c.is_active && LINE_TAX_KINDS.includes(c.kind)));
}

/** The code a new item starts with: the first active standard code, or none (F17-FR-004). */
export function defaultLineTaxCode(codes: readonly TaxCode[]): number | null {
  return codes.find((c) => c.is_active && c.kind === 'STANDARD')?.id ?? null;
}

/**
 * The message key for a party tax status that cannot be saved, or `null` when it can (F17-FR-004):
 * a registered party needs its tax number, and the other statuses carry none.
 */
export function partyTaxProblem(status: TaxStatus, taxNo: string): string | null {
  return status === 'REGISTERED' && taxNo.trim() === '' ? 'tax.party.taxNoRequired' : null;
}

/** The tax number to send with a status: only a registered party keeps one. */
export function partyTaxNoToSend(status: TaxStatus, taxNo: string): string {
  return status === 'REGISTERED' ? taxNo.trim() : '';
}
