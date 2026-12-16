// Pure helpers for the F16 ledger screens (accounts, books, bank reconciliation). Business rules
// live in Rust (F16-BR-007, F16-BR-008); these only shape input and pick the message to show.
import { isApiError } from '../../lib/api/transport';

/** A cash or bank account chosen in the books screen, as the select encodes it (`cash:12`, `bank:3`). */
export interface BookChoice {
  kind: 'CASH' | 'BANK';
  id: number;
}

export function encodeBookChoice(choice: BookChoice): string {
  return `${choice.kind === 'CASH' ? 'cash' : 'bank'}:${choice.id}`;
}

export function decodeBookChoice(value: string): BookChoice | null {
  const m = /^(cash|bank):(\d+)$/.exec(value);
  if (!m) return null;
  return { kind: m[1] === 'cash' ? 'CASH' : 'BANK', id: Number(m[2]) };
}

/** F16-BR-007: a difference must be zero, or explained by a reason of 3 to 200 characters. */
export function reasonIsValid(reason: string): boolean {
  const n = reason.trim().length;
  return n >= 3 && n <= 200;
}

/** Whether finishing needs a reason. */
export function needsDifferenceReason(difference: number): boolean {
  return difference !== 0;
}

/** Money the statement and the book should agree on: the amount must be positive (cents). */
export function adjustmentAmountIsValid(cents: number): boolean {
  return Number.isInteger(cents) && cents > 0;
}

/** Start of the current month as YYYY-MM-DD, for the default books range. */
export function monthStart(today: string): string {
  return `${today.slice(0, 8)}01`;
}

/** Whether a from/to range reads in order (empty bounds are open). */
export function rangeIsOrdered(from: string, to: string): boolean {
  return !from || !to || from <= to;
}

/** Maps a backend error to an i18n key for the common F16 codes, or null to show the message as is. */
export function ledgerErrorKey(e: unknown): string | null {
  if (!isApiError(e)) return null;
  switch (e.code) {
    case 'FORBIDDEN':
      return 'ledger.error.permission';
    case 'CONFLICT':
      return e.details?.reason === 'RECONCILIATION_IN_PROGRESS'
        ? 'ledger.error.recInProgress'
        : e.details?.reason === 'NOT_DRAFT'
          ? 'ledger.error.notDraft'
          : null;
    default:
      return null;
  }
}

/** The reconciliation id of the draft already open, when a start is refused for one (F16-BR-008). */
export function openDraftId(e: unknown): number | null {
  if (!isApiError(e) || e.code !== 'CONFLICT') return null;
  if (e.details?.reason !== 'RECONCILIATION_IN_PROGRESS') return null;
  const id = e.details?.reconciliation_id;
  return typeof id === 'number' ? id : null;
}
