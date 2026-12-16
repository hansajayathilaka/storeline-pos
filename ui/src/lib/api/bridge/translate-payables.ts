// Pure translations for F12 supplier payables: the supplier ledger, open items, the overdue total and
// the last GRN on a supplier card. Owed amounts are positive, as the backend has them: a positive ledger
// line is a credit (owed to the supplier), a negative one a debit (paid or settled).
// Derived here, not by the backend: `overdue_days` (days from the due date to the ageing date) and a
// missing due date, which takes the document date. The backend should return both (see the docs).
import type { BackendResponse } from './backend';
import { bridgeFault } from './backend';
import type { Cents, Ymd } from '../contract/common';
import type {
  ApEntry,
  ApOpenItem,
  ApOpenStatus,
  SupplierCard,
  SupplierNote,
  SupplierNoteKind,
  SupplierNotePostRequest,
} from '../contract/payables';
import type { BackendRequest } from './backend';

type BApItem = BackendResponse<'ap_open_items'>['items'][number];
type BLedger = BackendResponse<'ap_ledger'>;
type BAgeingRow = BackendResponse<'ap_ageing'>['rows'][number];
type BGrnSummary = BackendResponse<'grn_search'>['rows'][number];

/** Whole days from `from` to `to` (both `YYYY-MM-DD`, read as UTC dates). Negative when `to` is earlier. */
export function daysBetween(from: Ymd, to: Ymd): number {
  const ms = Date.parse(`${to}T00:00:00Z`) - Date.parse(`${from}T00:00:00Z`);
  return Math.round(ms / 86_400_000);
}

/** The backend status names as the screens have them (`PART_PAID` is shown as `PARTLY_PAID`). */
export function apStatusFromBackend(status: string): ApOpenStatus {
  switch (status) {
    case 'OPEN':
      return 'OPEN';
    case 'PART_PAID':
      return 'PARTLY_PAID';
    case 'SETTLED':
      return 'SETTLED';
    default:
      throw bridgeFault(
        'INTERNAL',
        'The app could not read the payables status. Please try again.',
      );
  }
}

/** GRN numbers to their ids, for the rows that open a GRN. A GRN not in the list has no id (not linked). */
export function grnIdsByNumber(rows: BGrnSummary[]): Map<string, number> {
  const ids = new Map<string, number>();
  for (const r of rows) {
    if (r.number !== null) ids.set(r.number, r.id);
  }
  return ids;
}

/** Overdue money: the owed amount past its due date, from the supplier's ageing row (all buckets but "not due"). */
export function overdueTotal(row: BAgeingRow | undefined): Cents {
  if (!row) return 0;
  return row.total - (row.buckets[0] ?? 0);
}

export function apOpenItemFromBackend(
  item: BApItem,
  input: { asOf: Ymd; docIds: Map<string, number> },
): ApOpenItem {
  const dueDate = item.due_date ?? item.business_date;
  return {
    id: item.entry_id,
    supplier_id: item.supplier_id,
    doc_type: item.doc_type,
    doc_id: item.doc_type === 'GRN' ? (input.docIds.get(item.doc_no) ?? null) : null,
    doc_no: item.doc_no,
    supplier_invoice_no: item.supplier_invoice_no ?? '',
    doc_date: item.business_date,
    due_date: dueDate,
    original_amount: item.amount,
    open_amount: item.open_amount,
    status: apStatusFromBackend(item.status),
    overdue_days: Math.max(0, daysBetween(dueDate, input.asOf)),
  };
}

/**
 * The supplier ledger as the screen has it: one entry per backend line, in the backend's order, with
 * the balance after it. The backend has no date range, so `from` and `to` (inclusive) filter the lines
 * after the balances are read: each entry keeps the running balance from the start of the ledger.
 */
export function apLedgerFromBackend(
  res: BLedger,
  input: { docIds: Map<string, number>; from?: Ymd; to?: Ymd },
): ApEntry[] {
  return res.lines
    .map((line, i) => ({ line, id: i + 1 }))
    .filter(
      ({ line }) =>
        (input.from === undefined || line.business_date >= input.from) &&
        (input.to === undefined || line.business_date <= input.to),
    )
    .map(({ line, id }) => ({
      id,
      supplier_id: res.supplier_id,
      business_date: line.business_date,
      doc_type: line.doc_type,
      doc_id: line.doc_type === 'GRN' ? (input.docIds.get(line.doc_no) ?? null) : null,
      doc_no: line.doc_no,
      // The backend line has no description; the screen's description column stays blank.
      description: '',
      debit: line.amount < 0 ? -line.amount : 0,
      credit: line.amount > 0 ? line.amount : 0,
      running_balance: line.balance,
    }));
}

/** The last posted GRN of a supplier: the newest of the supplier's GRNs (the backend lists newest first). */
export function lastGrnFromBackend(rows: BGrnSummary[]): SupplierCard['last_grn'] {
  const last = rows.find((r) => r.number !== null);
  if (!last || last.number === null) return null;
  return {
    id: last.id,
    number: last.number,
    business_date: last.business_date,
    grand_total: last.grand_total,
  };
}

/**
 * The payables parts of a supplier card (the master part comes from `supplierCardFromBackend`): the
 * overdue amount from the ageing, the open items, the ledger and the last GRN, from the payables reads.
 */
export function supplierCardPayables(input: {
  asOf: Ymd;
  openItems: BApItem[];
  ledger: BLedger;
  ageingRow: BAgeingRow | undefined;
  grns: BGrnSummary[];
}): Pick<SupplierCard, 'overdue_total' | 'open_items' | 'ledger' | 'last_grn'> {
  const docIds = grnIdsByNumber(input.grns);
  return {
    overdue_total: overdueTotal(input.ageingRow),
    open_items: input.openItems.map((i) => apOpenItemFromBackend(i, { asOf: input.asOf, docIds })),
    ledger: apLedgerFromBackend(input.ledger, { docIds }),
    last_grn: lastGrnFromBackend(input.grns),
  };
}

// ── F12 supplier notes (F12-FR-030/031) ───────────────────────────────────────

type BSupplierNote = BackendResponse<'supplier_note_post'>['note'];

/**
 * A supplier note as the backend takes it. Optional fields are left out, not sent as `undefined`;
 * the backend takes no acknowledged warnings for a note, so the list is sent empty.
 */
export function supplierNoteToBackend(
  req: SupplierNotePostRequest,
): BackendRequest<'supplier_note_post'> {
  return {
    client_request_id: req.client_request_id,
    kind: req.kind,
    supplier_id: req.supplier_id,
    ...(req.business_date !== undefined ? { business_date: req.business_date } : {}),
    reason: req.reason,
    lines: req.lines.map((l) => ({
      description: l.description,
      ...(l.amount !== undefined ? { amount: l.amount } : {}),
      ...(l.percent_bp !== undefined ? { percent_bp: l.percent_bp } : {}),
      ...(l.gl_account_id !== undefined ? { gl_account_id: l.gl_account_id } : {}),
      ...(l.owed_entry_id !== undefined ? { owed_entry_id: l.owed_entry_id } : {}),
    })),
    acknowledged_warnings: [],
  };
}

/** A posted supplier note as the screen reads it. */
export function supplierNoteFromBackend(n: BSupplierNote): SupplierNote {
  return {
    id: n.id,
    number: n.number,
    kind: n.kind as SupplierNoteKind,
    business_date: n.business_date,
    supplier_id: n.supplier_id,
    supplier_name: n.supplier_name,
    reason: n.reason,
    total: n.total,
    lines: n.lines.map((l) => ({
      line_no: l.line_no,
      owed_entry_id: l.owed_entry_id ?? null,
      invoice_no: l.invoice_no ?? null,
      description: l.description,
      gl_account_id: l.gl_account_id,
      gl_account_code: l.gl_account_code,
      amount: l.amount,
    })),
    journal_number: n.journal_number ?? null,
  };
}
