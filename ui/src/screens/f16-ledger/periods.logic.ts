// Pure helpers for the periods and year-end screen (F16-FR-040..042). The rules live in Rust:
// these only decide which keys and buttons are offered, and which message to show.
import type { Warning } from '../../lib/api/generated/Warning';
import type {
  FiscalYear,
  GlPeriod,
  YearCloseCheck,
  YearClosePreview,
} from '../../lib/api/contract/ledger';
import { isApiError } from '../../lib/api/transport';

export type YearStatus = 'OPEN' | 'CLOSED' | 'LOCKED';

/** The checklist keys the backend returns, in the order the wizard shows them. */
export const YEAR_CHECK_ORDER = [
  'PERIODS_OPEN',
  'PRIOR_YEAR_OPEN',
  'UNBALANCED_ENTRIES',
  'DRAFT_DOCUMENTS',
  'ACCOUNT_MISSING',
  'YEAR_LOCKED',
] as const;

/** Reason of a refused period reopen or year close, mapped to an i18n key. */
const REASON_KEYS: Record<string, string> = {
  YEAR_LOCKED: 'ledger.periods.error.yearLocked',
  PERIODS_OPEN: 'ledger.periods.error.periodsOpen',
  PRIOR_YEAR_OPEN: 'ledger.periods.error.priorYearOpen',
  UNBALANCED_ENTRIES: 'ledger.periods.error.unbalanced',
  DRAFT_DOCUMENTS: 'ledger.periods.error.drafts',
  ACCOUNT_MISSING: 'ledger.periods.error.accountMissing',
  DRAFT_DOCUMENTS_IN_PERIOD: 'ledger.periods.error.drafts',
};

/** Permissions the screen checks before it offers an action (the backend checks again). */
export interface PeriodPermissions {
  view: boolean;
  close: boolean;
  reopen: boolean;
  setup: boolean;
  yearClose: boolean;
}

/** Whether a period can be closed now: it is open and its year is not locked. */
export function canClosePeriod(
  period: GlPeriod,
  year: FiscalYear,
  perms: PeriodPermissions,
): boolean {
  return perms.close && period.status === 'OPEN' && year.status === 'OPEN';
}

/** Whether a period can be re-opened: Owner only, a closed period in a year that is not locked. */
export function canReopenPeriod(
  period: GlPeriod,
  year: FiscalYear,
  perms: PeriodPermissions,
): boolean {
  return perms.reopen && period.status === 'CLOSED' && year.status === 'OPEN';
}

/** Whether the year-end wizard can be opened for a year. */
export function canStartYearClose(year: FiscalYear, perms: PeriodPermissions): boolean {
  return perms.yearClose && year.status === 'OPEN';
}

/** Periods closed in a year, for the list ("10 of 12 closed"). */
export function closedCount(year: FiscalYear): number {
  return year.periods.filter((p) => p.status === 'CLOSED').length;
}

/** Re-opening needs a reason of at least 3 characters (backend rule). */
export function reopenReasonIsValid(reason: string): boolean {
  return reason.trim().length >= 3;
}

/** A new fiscal year starts between 2000 and 2100 (backend rule). */
export function startYearIsValid(value: number): boolean {
  return Number.isInteger(value) && value >= 2000 && value <= 2100;
}

/** The label of each checklist item (explicit keys, so every string is found by the i18n check). */
const CHECK_LABEL: Record<(typeof YEAR_CHECK_ORDER)[number], string> = {
  PERIODS_OPEN: 'ledger.periods.check.periodsOpen',
  PRIOR_YEAR_OPEN: 'ledger.periods.check.priorYearOpen',
  UNBALANCED_ENTRIES: 'ledger.periods.check.unbalanced',
  DRAFT_DOCUMENTS: 'ledger.periods.check.drafts',
  ACCOUNT_MISSING: 'ledger.periods.check.accountMissing',
  YEAR_LOCKED: 'ledger.periods.check.yearOpen',
};

/**
 * The checklist in display order. A check missing from the response is shown as not passed,
 * so an incomplete answer never reads as ready.
 */
export function orderedChecks(
  preview: YearClosePreview,
): { key: string; labelKey: string; passed: boolean }[] {
  const byKey = new Map<string, YearCloseCheck>(preview.checks.map((c) => [c.key, c]));
  return YEAR_CHECK_ORDER.map((key) => ({
    key,
    labelKey: CHECK_LABEL[key],
    passed: byKey.get(key)?.passed ?? false,
  }));
}

/**
 * Whether the year can be closed now: every check passes, and every warning is acknowledged.
 * The confirmation text must match the year name exactly.
 */
export function yearCloseReady(
  preview: YearClosePreview,
  acknowledged: ReadonlySet<string>,
  typedName: string,
  yearName: string,
): boolean {
  return (
    preview.can_close &&
    preview.warnings.every((w) => acknowledged.has(w.key)) &&
    typedName.trim() === yearName
  );
}

/** Warning keys the user must acknowledge, in the order they arrive. */
export function warningKeys(warnings: Warning[]): string[] {
  return warnings.map((w) => w.key);
}

/** The i18n key and parameters that describe one warning. */
export function warningText(w: Warning): { key: string; params: Record<string, string> } {
  if (w.key.startsWith('BANK_NOT_RECONCILED:')) {
    return {
      key: 'ledger.periods.warn.bankNotReconciled',
      params: { code: w.key.slice('BANK_NOT_RECONCILED:'.length) },
    };
  }
  return { key: 'ledger.periods.warn.generic', params: { key: w.key } };
}

/** Warnings a period close returned as a refusal (its details list them), or none. */
export function refusedWarnings(e: unknown): Warning[] {
  if (!isApiError(e)) return [];
  const list = e.details?.warnings;
  return Array.isArray(list) ? (list as Warning[]) : [];
}

/** Maps a backend refusal to an i18n key for the periods screen, or null to show the message. */
export function periodsErrorKey(e: unknown): string | null {
  if (!isApiError(e)) return null;
  if (e.code === 'FORBIDDEN') return 'ledger.error.permission';
  if (e.code === 'VALIDATION' && refusedWarnings(e).length > 0) {
    return 'ledger.periods.error.acknowledge';
  }
  const reason = typeof e.details?.reason === 'string' ? e.details.reason : '';
  return REASON_KEYS[reason] ?? null;
}

/** Years for the list: the name and the status, with the count of closed periods. */
export function yearRowLabel(year: FiscalYear): string {
  return `${year.name} · ${year.status} · ${closedCount(year)}/${year.periods.length}`;
}

/** Status text key for a year or a period. */
export function statusKey(status: string): string {
  switch (status) {
    case 'OPEN':
      return 'ledger.periods.status.open';
    case 'CLOSED':
      return 'ledger.periods.status.closed';
    case 'LOCKED':
      return 'ledger.periods.status.locked';
    default:
      return 'ledger.periods.status.unknown';
  }
}

/** Keep the cursor inside the list after the rows change. */
export function clampCursor(cursor: number, length: number): number {
  if (length <= 0) return 0;
  return Math.min(Math.max(0, cursor), length - 1);
}
