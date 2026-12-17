// Pure helpers for the manual voucher screens (F16-FR-020..023): payment (PV-), receipt (RV-),
// transfer (DEP-) and the general journal (JV-). Business rules live in Rust (F16-BR-001/002, the
// method and account checks in `gl_voucher_post`); these helpers shape the request, check the
// obvious problems before the round trip, and pick the message key to show. Money is integer cents.
import type { GlAccount } from '../../lib/api/types';
import type {
  GlJournalPostRequest,
  GlVoucherPostRequest,
  GlVoucherLineInput,
  JournalLineInput,
} from '../../lib/api/contract/vouchers';
import { decodeBookChoice, encodeBookChoice, type BookChoice } from './ledger.logic';

export type VoucherKind = 'PAYMENT' | 'RECEIPT' | 'TRANSFER';
export type PayMethod = 'CASH' | 'CHEQUE' | 'BANK_TRANSFER';
export type PartyType = '' | 'CUSTOMER' | 'SUPPLIER' | 'MECHANIC';

/** One line of a payment or receipt voucher: an account, a description and an amount in cents. */
export interface VoucherLineDraft {
  accountId: string;
  description: string;
  amount: number | null;
}

/** The form of a payment, receipt or transfer. `side` is the cash or bank account (`cash:3`, `bank:2`). */
export interface VoucherDraft {
  kind: VoucherKind;
  date: string;
  /** Paid from (payment), received into (receipt) or the source of a transfer. */
  side: string;
  /** The destination of a transfer. */
  toSide: string;
  method: PayMethod;
  /** The payee (payment, required) or the payer (receipt, optional). */
  party: string;
  narration: string;
  lines: VoucherLineDraft[];
  /** The transfer amount in cents. */
  amount: number | null;
}

/** The longest payee or payer name the backend accepts (F16-FR-020). */
export const PAYEE_MAX = 80;
/** The shortest and longest voucher reversal reasons (F16-FR-023, F16-BR-003). */
export const REVERSAL_REASON_MIN = 3;
export const REVERSAL_REASON_MAX = 200;

export function emptyVoucherDraft(kind: VoucherKind, date: string): VoucherDraft {
  return {
    kind,
    date,
    side: '',
    toSide: '',
    method: 'CASH',
    party: '',
    narration: '',
    lines: [{ accountId: '', description: '', amount: null }],
    amount: null,
  };
}

/** The payment methods a cash or bank account can take (a cheque needs a bank account, F16-FR-020). */
export function methodsFor(kind: VoucherKind, side: string): PayMethod[] {
  const choice = decodeBookChoice(side);
  if (kind === 'PAYMENT') {
    if (choice?.kind === 'CASH') return ['CASH'];
    if (choice?.kind === 'BANK') return ['CHEQUE', 'BANK_TRANSFER'];
    return ['CASH', 'CHEQUE', 'BANK_TRANSFER'];
  }
  if (choice?.kind === 'CASH') return ['CASH'];
  if (choice?.kind === 'BANK') return ['BANK_TRANSFER'];
  return ['CASH', 'BANK_TRANSFER'];
}

/** Keeps the method when the chosen account allows it, otherwise the first method it does. */
export function methodFor(kind: VoucherKind, side: string, current: PayMethod): PayMethod {
  const allowed = methodsFor(kind, side);
  return allowed.includes(current) ? current : (allowed[0] ?? 'CASH');
}

/** Accounts a voucher or journal line can post to: active, manual, not control (F16-BR-002). */
export function postableAccounts(accounts: readonly GlAccount[]): GlAccount[] {
  return accounts.filter((a) => a.is_active && a.allow_manual && !a.is_control);
}

/** Cash and bank accounts as one list for a side picker: `{ value, label }`. */
export function sideOptions(
  cash: readonly { id: number; name: string }[],
  bank: readonly { id: number; name: string }[],
): { value: string; label: string }[] {
  return [
    ...cash.map((c) => ({ value: encodeBookChoice({ kind: 'CASH', id: c.id }), label: c.name })),
    ...bank.map((b) => ({ value: encodeBookChoice({ kind: 'BANK', id: b.id }), label: b.name })),
  ];
}

/** Sum of the amounts of the lines that have one (cents). */
export function linesTotal(lines: readonly VoucherLineDraft[]): number {
  return lines.reduce((sum, l) => sum + (l.amount ?? 0), 0);
}

/**
 * The first problem with a payment, receipt or transfer, as an i18n key, or null when it can be
 * sent. Account rules (control, manual, same account as the cash or bank side) are checked by the
 * backend, which returns them as field errors.
 */
export function checkVoucher(d: VoucherDraft): string | null {
  if (!isYmd(d.date)) return 'voucher.error.date';
  const from = decodeBookChoice(d.side);
  if (d.kind === 'TRANSFER') {
    const to = decodeBookChoice(d.toSide);
    if (!from) return 'voucher.error.side';
    if (!to) return 'voucher.error.toSide';
    if (from.kind === to.kind && from.id === to.id) return 'voucher.error.sameAccount';
    if (d.amount === null || !isPositiveCents(d.amount)) return 'voucher.error.amount';
    return null;
  }
  if (!from) return 'voucher.error.side';
  if (!methodsFor(d.kind, d.side).includes(d.method)) return 'voucher.error.method';
  const party = d.party.trim();
  if (d.kind === 'PAYMENT' && party === '') return 'voucher.error.payee';
  if (party.length > PAYEE_MAX) return 'voucher.error.payeeLength';
  if (d.lines.length === 0) return 'voucher.error.lines';
  for (const line of d.lines) {
    if (line.accountId === '') return 'voucher.error.lineAccount';
    if (line.amount === null || !isPositiveCents(line.amount)) return 'voucher.error.lineAmount';
  }
  return null;
}

/** The `gl_voucher_post` request for a checked draft. */
export function voucherRequest(d: VoucherDraft, clientRequestId: string): GlVoucherPostRequest {
  const from = decodeBookChoice(d.side);
  const narration = d.narration.trim();
  if (d.kind === 'TRANSFER') {
    const to = decodeBookChoice(d.toSide);
    return {
      client_request_id: clientRequestId,
      kind: 'TRANSFER',
      business_date: d.date,
      ...sideFields(from, false),
      ...sideFields(to, true),
      lines: [],
      amount: d.amount ?? 0,
      ...(narration ? { narration } : {}),
    };
  }
  const party = d.party.trim();
  const lines: GlVoucherLineInput[] = d.lines.map((l) => ({
    account_id: Number(l.accountId),
    amount: l.amount ?? 0,
    ...(l.description.trim() ? { description: l.description.trim() } : {}),
  }));
  return {
    client_request_id: clientRequestId,
    kind: d.kind,
    business_date: d.date,
    method: d.method,
    ...sideFields(from, false),
    lines,
    ...(party ? { payee: party } : {}),
    ...(narration ? { narration } : {}),
  };
}

/** The cash or bank id field of one side: the destination of a transfer, or the source otherwise. */
function sideFields(
  choice: BookChoice | null,
  destination: boolean,
): Partial<
  Pick<
    GlVoucherPostRequest,
    'cash_account_id' | 'bank_account_id' | 'to_cash_account_id' | 'to_bank_account_id'
  >
> {
  if (!choice) return {};
  if (destination) {
    return choice.kind === 'CASH'
      ? { to_cash_account_id: choice.id }
      : { to_bank_account_id: choice.id };
  }
  return choice.kind === 'CASH' ? { cash_account_id: choice.id } : { bank_account_id: choice.id };
}

// ── General journal (F16-FR-023) ──────────────────────────────────────────

export interface JournalLineDraft {
  accountId: string;
  debit: number | null;
  credit: number | null;
  description: string;
  partyType: PartyType;
  partyId: string;
}

export interface JournalDraft {
  date: string;
  narration: string;
  lines: JournalLineDraft[];
  /** Reverse the journal automatically on `reversalDate` (F16-FR-023, optional). */
  autoReverse: boolean;
  reversalDate: string;
}

export function emptyJournalDraft(date: string): JournalDraft {
  return {
    date,
    narration: '',
    lines: [blankJournalLine(), blankJournalLine()],
    autoReverse: false,
    reversalDate: '',
  };
}

export function blankJournalLine(): JournalLineDraft {
  return { accountId: '', debit: null, credit: null, description: '', partyType: '', partyId: '' };
}

/** Σ debit and Σ credit of the journal lines (cents), and whether they agree. */
export function journalTotals(lines: readonly JournalLineDraft[]): {
  debit: number;
  credit: number;
  balanced: boolean;
  difference: number;
} {
  const debit = lines.reduce((s, l) => s + (l.debit ?? 0), 0);
  const credit = lines.reduce((s, l) => s + (l.credit ?? 0), 0);
  return { debit, credit, balanced: debit === credit && debit > 0, difference: debit - credit };
}

/** The first problem with a journal, as an i18n key, or null when it can be sent (F16-BR-001). */
export function checkJournal(d: JournalDraft): string | null {
  if (!isYmd(d.date)) return 'voucher.error.date';
  if (d.narration.trim() === '') return 'voucher.error.narration';
  const used = d.lines.filter((l) => l.accountId !== '' || l.debit !== null || l.credit !== null);
  if (used.length < 2) return 'voucher.error.journalLines';
  for (const l of used) {
    if (l.accountId === '') return 'voucher.error.lineAccount';
    const hasDebit = l.debit !== null && l.debit !== 0;
    const hasCredit = l.credit !== null && l.credit !== 0;
    if (hasDebit === hasCredit) return 'voucher.error.oneSide';
    if (
      (hasDebit && !isPositiveCents(l.debit ?? 0)) ||
      (hasCredit && !isPositiveCents(l.credit ?? 0))
    ) {
      return 'voucher.error.lineAmount';
    }
    if (l.partyType !== '' && l.partyId.trim() === '') return 'voucher.error.partyId';
  }
  if (!journalTotals(used).balanced) return 'voucher.error.unbalanced';
  if (d.autoReverse) {
    if (!isYmd(d.reversalDate)) return 'journal.error.reversalDate';
    // ISO dates compare as text: the reversal must come after the journal (F16-FR-023).
    if (d.reversalDate <= d.date) return 'journal.error.reversalAfter';
  }
  return null;
}

/** The i18n key of a register row's automatic reversal state (F16-FR-023). */
export function autoReverseKey(
  status: string,
): 'journal.auto.PENDING' | 'journal.auto.DONE' | 'journal.auto.CANCELLED' {
  if (status === 'DONE') return 'journal.auto.DONE';
  if (status === 'CANCELLED') return 'journal.auto.CANCELLED';
  return 'journal.auto.PENDING';
}

/** The `gl_journal_post` request for a checked journal (lines with no amount are left out). */
export function journalRequest(d: JournalDraft, clientRequestId: string): GlJournalPostRequest {
  const lines: JournalLineInput[] = d.lines
    .filter((l) => l.accountId !== '' && (l.debit !== null || l.credit !== null))
    .map((l) => ({
      account_id: Number(l.accountId),
      debit: l.debit ?? 0,
      credit: l.credit ?? 0,
      ...(l.description.trim() ? { description: l.description.trim() } : {}),
      ...(l.partyType !== '' && l.partyId.trim() !== ''
        ? { party_type: l.partyType, party_id: Number(l.partyId) }
        : {}),
    }));
  return {
    client_request_id: clientRequestId,
    business_date: d.date,
    narration: d.narration.trim(),
    ...(d.autoReverse ? { reversal_date: d.reversalDate } : {}),
    lines,
  };
}

/** One post attempt: its client request id and the payload it was made for. */
export interface PostAttempt {
  id: string;
  key: string;
}

/**
 * The request id for a post. A retry of the same payload reuses the id, so a lost answer cannot
 * post twice (CLAUDE.md rule 9). A changed payload gets a new id: the backend would otherwise
 * answer the first request again and drop the change.
 */
export function nextAttempt<B extends object>(
  prev: PostAttempt | null,
  body: B,
  newId: () => string,
): PostAttempt {
  const key = JSON.stringify(body);
  return prev !== null && prev.key === key ? prev : { id: newId(), key };
}

/** A reversal reason of 3 to 200 characters (the backend refuses shorter ones). */
export function reversalReasonProblem(reason: string): string | null {
  const n = reason.trim().length;
  if (n < REVERSAL_REASON_MIN) return 'voucher.error.reason';
  if (n > REVERSAL_REASON_MAX) return 'voucher.error.reasonLength';
  return null;
}

/** A posted voucher or journal entry can be reversed once; a reversed one shows no action (F16-BR-003). */
export function canReverse(status: string): boolean {
  return status === 'POSTED';
}

function isYmd(value: string): boolean {
  return /^\d{4}-\d{2}-\d{2}$/.test(value);
}

function isPositiveCents(value: number): boolean {
  return Number.isInteger(value) && value > 0;
}
