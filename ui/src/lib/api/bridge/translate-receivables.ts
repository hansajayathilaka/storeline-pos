// Pure translations for F10 receipts and receivables (open items, ledger, ageing) and F11 cheques
// (register and the cheque actions the screen has). Each function reads or builds one shape; the
// routes (routes.ts) make the calls and resolve the names (bank) to ids.
import type { BackendRequest, BackendResponse } from './backend';
import type { Cents, Ymd } from '../contract/common';
import type {
  AgeingBucketDef,
  ArAgeingResult,
  ArDocType,
  ArEntry,
  ArOpenItem,
  ArWriteOffRequest,
  ArWriteOffResult,
  CustomerNoteKind,
  CustomerNotePostRequest,
  CustomerNote,
  Receipt,
  ReceiptTenderInput,
  ReceiptValidateResult,
} from '../contract/receivables';
import type {
  BankAccount,
  Cheque,
  ChequeDirection,
  ChequeDueFilter,
  ChequeReturnReason,
  ChequeStatus,
} from '../contract/p1';
import { fieldFault } from './backend';

type BReceipt = BackendResponse<'receipt_get'>;
type BValidate = BackendResponse<'receipt_validate'>;
type BOpenItem = BackendResponse<'ar_open_items'>['items'][number];
type BLedgerLine = BackendResponse<'ar_ledger'>['lines'][number];
type BAgeing = BackendResponse<'ar_ageing'>;
type BChequeRow = BackendResponse<'cheques_search'>['cheques'][number];
type BTenderIn = BackendRequest<'receipt_post'>['tenders'][number];

// ── F10 receipts ───────────────────────────────────────────────────────────────

/**
 * A receipt's tenders as the backend takes them. `bankId` resolves a cheque's bank name; the route
 * looks it up and refuses a name that is not in the active list.
 */
export function receiptTenderToBackend(
  t: ReceiptTenderInput,
  bankId: number | undefined,
): BTenderIn {
  if (t.kind === 'CHEQUE') {
    if (!t.cheque || bankId === undefined) {
      throw fieldFault('tenders', 'A cheque receipt needs its bank, branch, number and date.');
    }
    return {
      kind: t.kind,
      amount: t.amount,
      ...(t.reference ? { reference: t.reference } : {}),
      cheque: {
        bank_id: bankId,
        branch: t.cheque.branch,
        cheque_no: t.cheque.cheque_no,
        cheque_date: t.cheque.cheque_date,
      },
    };
  }
  return {
    kind: t.kind,
    amount: t.amount,
    ...(t.reference ? { reference: t.reference } : {}),
  };
}

/** The receipt request. Auto-allocation is the only mode the screen has: the tender goes to the oldest items. */
export function receiptRequestToBackend(input: {
  customerId: number;
  businessDate?: Ymd;
  tenders: BTenderIn[];
  note?: string;
  clientRequestId: string;
  acknowledged: string[];
}): BackendRequest<'receipt_post'> {
  return {
    client_request_id: input.clientRequestId,
    customer_id: input.customerId,
    ...(input.businessDate ? { business_date: input.businessDate } : {}),
    tenders: input.tenders,
    allocations: [],
    auto_allocate: true,
    acknowledged_warnings: input.acknowledged,
    ...(input.note ? { notes: input.note } : {}),
  };
}

export function receiptFromBackend(d: BReceipt): Receipt {
  return {
    id: d.id,
    number: d.number,
    business_date: d.business_date,
    customer_id: d.customer_id,
    customer_name: d.customer_name,
    tenders: d.tenders.map((t) => ({
      kind: t.kind,
      amount: t.amount,
      ...(t.reference !== null ? { reference: t.reference } : {}),
    })),
    total: d.tender_total,
    applied_amount: d.allocated_total,
    advance_amount: d.advance_amount,
    note: d.notes ?? '',
    posted_at: d.posted_at,
    // The backend receipt detail has no request id; the UI does not show it.
    client_request_id: '',
  };
}

/** The validation result for the screen: the allocation preview, the advance, and any warnings or errors. */
export function receiptValidateFromBackend(input: {
  customerId: number;
  customerName: string;
  openTotal: Cents;
  res: BValidate;
}): ReceiptValidateResult {
  return {
    customer_id: input.customerId,
    customer_name: input.customerName,
    open_total: input.openTotal,
    allocations: input.res.allocations.map((a) => ({
      open_item_id: a.debit_entry_id,
      doc_no: a.doc_no,
      doc_date: a.business_date,
      due_date: a.due_date ?? '',
      original_amount: a.original_amount,
      open_amount: a.open_before,
      proposed: a.amount,
    })),
    advance_amount: input.res.advance_amount,
    warnings: input.res.warnings,
    errors: input.res.errors,
  };
}

// ── F10 receivables ────────────────────────────────────────────────────────────

/**
 * The screen's name for a backend AR document type. The card links an invoice by `INVOICE`, so the
 * backend's `SALE` is shown as that; the note types map to the credit and debit note names.
 */
export function arDocTypeFromBackend(docType: string): string {
  switch (docType) {
    case 'SALE':
      return 'INVOICE';
    case 'SALE_VOID':
      return 'INVOICE_VOID';
    case 'SALE_RETURN':
    case 'CUSTOMER_CREDIT_NOTE':
      return 'CREDIT_NOTE';
    case 'CUSTOMER_DEBIT_NOTE':
      return 'DEBIT_NOTE';
    default:
      return docType;
  }
}

/** An open item as the screen reads it. The backend item has no customer id: the caller passes it. */
export function openItemFromBackend(item: BOpenItem, customerId: number): ArOpenItem {
  return {
    id: item.entry_id,
    customer_id: customerId,
    doc_type: arDocTypeFromBackend(item.doc_type) as ArDocType,
    doc_id: item.doc_id,
    doc_no: item.doc_no,
    doc_date: item.business_date,
    due_date: item.due_date ?? '',
    original_amount: item.original_amount,
    open_amount: item.open_amount,
    status: item.status,
    overdue_days: item.overdue_days ?? 0,
  };
}

/**
 * The ledger as the screen reads it: one row per backend line. The backend keeps the opening balance
 * apart, so a non-zero opening balance is shown as the first row (`doc_type` BALANCE, id 0) so the
 * running balance starts from it.
 */
export function ledgerFromBackend(
  customerId: number,
  opening: Cents,
  lines: BLedgerLine[],
): ArEntry[] {
  const rows: ArEntry[] = lines.map((l) => ({
    id: l.entry_id,
    customer_id: customerId,
    business_date: l.business_date,
    doc_type: arDocTypeFromBackend(l.doc_type),
    doc_id: null,
    doc_no: l.doc_no,
    // The backend ledger line has no description: the document number is the reference shown.
    description: '',
    debit: l.debit,
    credit: l.credit,
    running_balance: l.running_balance,
  }));
  if (opening === 0) return rows;
  return [
    {
      id: 0,
      customer_id: customerId,
      business_date: '',
      doc_type: 'BALANCE',
      doc_id: null,
      doc_no: '',
      description: 'Balance brought forward',
      debit: 0,
      credit: 0,
      running_balance: opening,
    },
    ...rows,
  ];
}

/** Ageing columns: not yet due, one per limit, and the last column beyond the final limit. */
export function ageingBuckets(limits: number[]): AgeingBucketDef[] {
  return [
    { key: 'not_due', max_days: 0 },
    ...limits.map((l) => ({ key: `d${l}`, max_days: l })),
    { key: 'beyond', max_days: null },
  ];
}

export function ageingFromBackend(a: BAgeing): ArAgeingResult {
  const buckets = ageingBuckets(a.bucket_limits);
  const columnMap = (columns: number[]): Record<string, Cents> =>
    Object.fromEntries(buckets.map((b, i) => [b.key, columns[i] ?? 0]));
  return {
    as_of: a.as_of,
    buckets,
    rows: a.rows.map((r) => ({
      customer_id: r.customer_id,
      code: r.customer_code,
      name: r.customer_name,
      total: r.total,
      buckets: columnMap(r.columns),
    })),
    totals: columnMap(a.totals.columns),
    grand_total: a.totals.total,
  };
}

// ── F11 cheques ────────────────────────────────────────────────────────────────

/** A cheque as the register and the screen read it. Fields the backend row does not carry are blank. */
export function chequeFromBackend(row: BChequeRow): Cheque {
  return {
    id: row.id,
    direction: row.direction as ChequeDirection,
    status: row.status as ChequeStatus,
    customer_id: row.customer_id ?? null,
    customer_name: row.customer_name ?? null,
    supplier_id: row.supplier_id ?? null,
    supplier_name: row.supplier_name ?? null,
    payee: row.payee ?? '',
    bank: row.bank_name,
    branch: row.branch,
    cheque_no: row.cheque_no,
    cheque_date: row.cheque_date,
    // The backend row has no received date or source number; both read as blank.
    received_date: '',
    amount: row.amount,
    source_type: row.source_type,
    source_no: '',
    deposit_id: row.deposit_id ?? null,
    return_reason: row.return_reason ?? null,
    charges: row.charges,
    notes: row.notes ?? '',
  };
}

/** The "due" filter, in the same terms as the backend PDC register (F11-FR-003). */
export function dueMatches(due: ChequeDueFilter, row: BChequeRow): boolean {
  if (due === 'ALL') return true;
  // Only a held cheque (received or post-dated) has a due date to filter by.
  if (row.status !== 'RECEIVED' && row.status !== 'PDC') return false;
  const days = row.days_until_due;
  if (due === 'TODAY') return days === 0;
  if (due === 'OVERDUE') return days < 0;
  return days >= 1 && days <= 7;
}

export function chequesSearchToBackend(req: {
  query?: string;
  status?: ChequeStatus;
  direction?: ChequeDirection;
  party_id?: number;
  limit?: number;
}): BackendRequest<'cheques_search'> {
  const query = req.query?.trim() ?? '';
  // The backend filters a party by its side: a customer for receivable cheques (IN), a supplier for payable ones (OUT).
  let party: { customer_id: number } | { supplier_id: number } | Record<string, never> = {};
  if (req.party_id !== undefined) {
    if (req.direction === 'IN') party = { customer_id: req.party_id };
    else if (req.direction === 'OUT') party = { supplier_id: req.party_id };
    else {
      throw fieldFault('direction', 'Choose receivable or payable cheques to filter by a party.');
    }
  }
  return {
    ...(req.direction !== undefined ? { direction: req.direction } : {}),
    ...(req.status !== undefined ? { status: req.status } : {}),
    ...party,
    // The backend searches the cheque number; a typed query is matched against it.
    ...(query !== '' ? { cheque_no: query } : {}),
    ...(req.limit !== undefined ? { limit: req.limit } : {}),
  };
}

// ── F11 cheque actions and bank accounts ──────────────────────────────────────

type BDepositDetail = BackendResponse<'bank_deposit_post'>;
type BChequeDetail = BackendResponse<'cheque_get'>;
type BBankAccount = BackendResponse<'bank_accounts_list'>['bank_accounts'][number];

/** The cheque a detail answers (the backend detail carries the register row and its history). */
export function chequeFromDetail(d: BChequeDetail): Cheque {
  return chequeFromBackend(d.cheque);
}

/**
 * The cheque of a deposit the action was for: the deposited cheque itself when it is in the deposit,
 * else the first cheque of the deposit (a batch has one row per cheque).
 */
export function chequeFromDeposit(d: BDepositDetail, chequeId: number): Cheque {
  const row = d.cheques.find((c) => c.id === chequeId) ?? d.cheques[0];
  if (!row) throw fieldFault('cheque_id', 'The deposit has no cheque.');
  return chequeFromBackend(row);
}

/** The deposit draft, from the screen's bank account and cheques. The date is the deposit day. */
export function depositCreateToBackend(input: {
  clientRequestId: string;
  bankAccountId: number;
  depositDate?: Ymd;
  chequeIds: number[];
}): BackendRequest<'bank_deposit_create'> {
  return {
    client_request_id: input.clientRequestId,
    bank_account_id: input.bankAccountId,
    ...(input.depositDate !== undefined ? { business_date: input.depositDate } : {}),
    cheque_ids: input.chequeIds,
    cash_total: 0,
  };
}

/** Posts a deposit. The early-deposit approval is passed when a cheque is dated after the deposit day. */
export function depositPostToBackend(
  depositId: number,
  approvalToken: string | undefined,
): BackendRequest<'bank_deposit_post'> {
  return {
    deposit_id: depositId,
    ...(approvalToken ? { approval_token: approvalToken } : {}),
    acknowledged_warnings: [],
  };
}

/**
 * The cheques (of a deposit) dated after the deposit day. The backend refuses to post such a deposit
 * without the early-deposit approval (F11-BR-001), so the route checks it before it makes a draft.
 */
export function earlyChequeIds(
  depositDate: Ymd,
  cheques: { id: number; cheque_date: Ymd }[],
): number[] {
  return cheques.filter((c) => c.cheque_date > depositDate).map((c) => c.id);
}

export function returnToBackend(input: {
  chequeId: number;
  reason: ChequeReturnReason;
  charges: number;
  recover: boolean;
  businessDate?: Ymd;
  note?: string;
}): BackendRequest<'cheque_return'> {
  const note = input.note?.trim() ?? '';
  return {
    cheque_id: input.chequeId,
    reason: input.reason,
    charges: input.charges,
    recover: input.recover,
    ...(input.businessDate !== undefined ? { business_date: input.businessDate } : {}),
    ...(note !== '' ? { note } : {}),
  };
}

export function redepositToBackend(input: {
  clientRequestId: string;
  chequeId: number;
  bankAccountId: number;
  businessDate?: Ymd;
}): BackendRequest<'cheque_redeposit'> {
  return {
    client_request_id: input.clientRequestId,
    cheque_id: input.chequeId,
    bank_account_id: input.bankAccountId,
    ...(input.businessDate !== undefined ? { business_date: input.businessDate } : {}),
  };
}

export function bankAccountFromBackend(b: BBankAccount): BankAccount {
  return {
    id: b.id,
    name: b.name,
    bank_id: b.bank_id ?? null,
    bank_name: b.bank_name ?? null,
    branch: b.branch ?? null,
    account_no: b.account_no,
    gl_account_code: b.gl_account_code,
    next_cheque_no: b.next_cheque_no ?? null,
    is_active: b.is_active,
    row_version: b.row_version,
  };
}

// ── F10 customer notes and write-off (F10-FR-030/031) ──────────────────────────

type BCustomerNote = BackendResponse<'customer_note_post'>['note'];
type BWriteOff = BackendResponse<'ar_write_off'>;

/**
 * A customer note as the backend takes it. Optional fields are left out, not sent as `undefined`.
 * The lines keep their order: the backend numbers them 1, 2, …
 */
export function customerNoteToBackend(
  req: CustomerNotePostRequest,
): BackendRequest<'customer_note_post'> {
  return {
    client_request_id: req.client_request_id,
    kind: req.kind,
    customer_id: req.customer_id,
    ...(req.business_date !== undefined ? { business_date: req.business_date } : {}),
    reason: req.reason,
    lines: req.lines.map((l) => ({
      description: l.description,
      amount: l.amount,
      ...(l.gl_account_id !== undefined ? { gl_account_id: l.gl_account_id } : {}),
      ...(l.debit_entry_id !== undefined ? { debit_entry_id: l.debit_entry_id } : {}),
    })),
  };
}

/** A posted customer note as the screen reads it. */
export function customerNoteFromBackend(n: BCustomerNote): CustomerNote {
  return {
    id: n.id,
    number: n.number,
    kind: n.kind as CustomerNoteKind,
    source: n.source === 'WRITE_OFF' ? 'WRITE_OFF' : 'MANUAL',
    business_date: n.business_date,
    customer_id: n.customer_id,
    customer_name: n.customer_name,
    reason: n.reason,
    total: n.total,
    allocated_total: n.allocated_total,
    lines: n.lines.map((l) => ({
      line_no: l.line_no,
      debit_entry_id: l.debit_entry_id ?? null,
      doc_no: l.doc_no ?? null,
      description: l.description,
      gl_account_id: l.gl_account_id,
      gl_account_code: l.gl_account_code,
      amount: l.amount,
    })),
    journal_number: n.journal_number ?? null,
  };
}

/** The write-off request as the backend takes it (`customer_ids` empty = every eligible customer). */
export function writeOffToBackend(req: ArWriteOffRequest): BackendRequest<'ar_write_off'> {
  return {
    client_request_id: req.client_request_id,
    threshold: req.threshold,
    reason: req.reason,
    customer_ids: req.customer_ids,
    dry_run: req.dry_run,
    ...(req.business_date !== undefined ? { business_date: req.business_date } : {}),
  };
}

/** The write-off rows and total, as the screen shows them. A dry run has no note numbers. */
export function writeOffFromBackend(res: BWriteOff): ArWriteOffResult {
  return {
    business_date: res.business_date,
    threshold: res.threshold,
    posted: res.posted,
    total: res.total,
    rows: res.rows.map((r) => ({
      customer_id: r.customer_id,
      customer_code: r.customer_code,
      customer_name: r.customer_name,
      balance: r.balance,
      amount: r.amount,
      note_number: r.note_number ?? null,
    })),
  };
}
