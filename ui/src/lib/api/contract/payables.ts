// Supplier payables DTOs for slice 4 (F12 §3). Shaped like the ts-rs output (PA-15).
import type { Cents, Ymd } from './common';
import type { Supplier } from './master';
import type { CardItem } from './receivables';

/** The backend document type name, e.g. `GRN`, `SUPPLIER_PAYMENT`, `SUPPLIER_BILL`. */
export type ApDocType = string;
export type ApOpenStatus = 'OPEN' | 'PARTLY_PAID' | 'SETTLED';

export interface ApOpenItem {
  id: number;
  supplier_id: number;
  doc_type: ApDocType;
  doc_id: number | null;
  doc_no: string;
  supplier_invoice_no: string;
  doc_date: Ymd;
  due_date: Ymd;
  /** Positive is owed to the supplier, negative is a debit (advance). */
  original_amount: Cents;
  open_amount: Cents;
  status: ApOpenStatus;
  overdue_days: number;
}

export interface ApEntry {
  id: number;
  supplier_id: number;
  business_date: Ymd;
  doc_type: string;
  doc_id: number | null;
  doc_no: string;
  description: string;
  debit: Cents;
  credit: Cents;
  running_balance: Cents;
}

export interface ApLedgerRequest {
  supplier_id: number;
  from?: Ymd;
  to?: Ymd;
}

export interface SupplierCard {
  supplier: Supplier;
  /** What the shop owes the supplier: Σ payable items (F12-BR-001). */
  open_total: Cents;
  overdue_total: Cents;
  open_items: ApOpenItem[];
  ledger: ApEntry[];
  last_grn: { id: number; number: string; business_date: Ymd; grand_total: Cents } | null;
  last_payment: { id: number; number: string; business_date: Ymd; total: Cents } | null;
  items_supplied: CardItem[];
}

/** Credit note (reduces what is owed, SCN-) or debit note (increases it, SDN-), F12-FR-030/031. */
export type SupplierNoteKind = 'CREDIT' | 'DEBIT';

/**
 * One line of a supplier note. A credit note line may name the supplier invoice it applies to
 * (`owed_entry_id`), with an amount or a percentage of that invoice's open amount (`percent_bp`,
 * 500 = 5 %). The GL account defaults to Discount received on a credit note.
 */
export interface SupplierNoteLineInput {
  description: string;
  amount?: Cents;
  percent_bp?: number;
  gl_account_id?: number;
  owed_entry_id?: number;
}

export interface SupplierNotePostRequest {
  client_request_id: string;
  kind: SupplierNoteKind;
  supplier_id: number;
  business_date?: Ymd;
  reason: string;
  lines: SupplierNoteLineInput[];
}

export interface SupplierNoteLine {
  line_no: number;
  owed_entry_id: number | null;
  invoice_no: string | null;
  description: string;
  gl_account_id: number;
  gl_account_code: string;
  amount: Cents;
}

export interface SupplierNote {
  id: number;
  number: string;
  kind: SupplierNoteKind;
  business_date: Ymd;
  supplier_id: number;
  supplier_name: string;
  reason: string;
  total: Cents;
  lines: SupplierNoteLine[];
  journal_number: string | null;
}

export interface SupplierNotePostResult {
  note: SupplierNote;
}
