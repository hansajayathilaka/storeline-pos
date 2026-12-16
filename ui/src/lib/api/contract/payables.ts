// Supplier payables DTOs for slice 4 (F12 §3). Shaped like the ts-rs output (PA-15).
import type { Cents, Ymd } from './common';
import type { Supplier } from './master';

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
  open_total: Cents;
  overdue_total: Cents;
  open_items: ApOpenItem[];
  ledger: ApEntry[];
  last_grn: { id: number; number: string; business_date: Ymd; grand_total: Cents } | null;
  last_payment: { number: string; business_date: Ymd; total: Cents } | null;
  items_supplied: { item_id: number; code: string; description: string }[];
}
