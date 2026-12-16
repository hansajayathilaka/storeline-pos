// Receivables and cash-up DTOs for slice 3 (F10, F06 §3.4). Shaped like the ts-rs output (PA-15).
import type { Cents, FieldError, Iso, Warning, Ymd } from './common';
import type { Customer } from './master';

export type ArOpenStatus = 'OPEN' | 'PARTLY_PAID' | 'SETTLED';
export type ArDocType =
  'OPENING' | 'INVOICE' | 'RECEIPT' | 'ADVANCE' | 'ADJUSTMENT' | 'CREDIT_NOTE';

export interface ArOpenItem {
  id: number;
  customer_id: number;
  doc_type: ArDocType;
  doc_id: number | null;
  doc_no: string;
  doc_date: Ymd;
  due_date: Ymd;
  /** Debit is positive, credit (advance) is negative (F10-FR-010). */
  original_amount: Cents;
  open_amount: Cents;
  status: ArOpenStatus;
  overdue_days: number;
}

export interface ArEntry {
  id: number;
  customer_id: number;
  business_date: Ymd;
  doc_type: string;
  doc_id: number | null;
  doc_no: string;
  description: string;
  debit: Cents;
  credit: Cents;
  running_balance: Cents;
}

export interface ArLedgerRequest {
  customer_id: number;
  from?: Ymd;
  to?: Ymd;
}

export interface ArOpenItemsRequest {
  customer_id: number;
  include_settled?: boolean;
}

export interface ArAgeingRequest {
  as_of?: Ymd;
}

export interface AgeingBucketDef {
  key: string;
  /** Upper bound of the overdue window in days; null for the final bucket. */
  max_days: number | null;
}

export interface ArAgeingRow {
  customer_id: number;
  code: string;
  name: string;
  total: Cents;
  buckets: Record<string, Cents>;
}

export interface ArAgeingResult {
  as_of: Ymd;
  buckets: AgeingBucketDef[];
  rows: ArAgeingRow[];
  totals: Record<string, Cents>;
  grand_total: Cents;
}

export interface CustomerCard {
  customer: Customer;
  credit_available: Cents;
  open_total: Cents;
  overdue_total: Cents;
  open_items: ArOpenItem[];
  ledger: ArEntry[];
  last_invoice: { id: number; number: string; business_date: Ymd; net_total: Cents } | null;
  last_receipt: { number: string; business_date: Ymd; total: Cents } | null;
}

export type ReceiptKind = 'CASH' | 'CHEQUE' | 'CARD';

/** A cheque tender's details (F11-FR-001); the bank is named as the bank list has it. */
export interface ReceiptChequeInput {
  bank: string;
  branch: string;
  cheque_no: string;
  cheque_date: Ymd;
}

export interface ReceiptTenderInput {
  kind: ReceiptKind;
  amount: Cents;
  reference?: string;
  cheque?: ReceiptChequeInput;
}

export interface ReceiptValidateRequest {
  customer_id: number;
  amount: Cents;
}

export interface ReceiptAllocationPreview {
  open_item_id: number;
  doc_no: string;
  doc_date: Ymd;
  due_date: Ymd;
  original_amount: Cents;
  open_amount: Cents;
  proposed: Cents;
}

export interface ReceiptValidateResult {
  customer_id: number;
  customer_name: string;
  open_total: Cents;
  allocations: ReceiptAllocationPreview[];
  advance_amount: Cents;
  warnings: Warning[];
  errors: FieldError[];
}

export interface ReceiptPostRequest {
  customer_id: number;
  business_date?: Ymd;
  tenders: ReceiptTenderInput[];
  note?: string;
  client_request_id: string;
  /** Warnings the user confirmed. The bridge never acknowledges on the user's behalf. */
  acknowledged_warnings?: string[];
}

export interface Receipt {
  id: number;
  number: string;
  business_date: Ymd;
  customer_id: number;
  customer_name: string;
  /** Not in the backend receipt detail; left out. */
  user_id?: number;
  tenders: ReceiptTenderInput[];
  total: Cents;
  applied_amount: Cents;
  advance_amount: Cents;
  note: string;
  posted_at: Iso;
  client_request_id: string;
}

export interface ReceiptPostResult {
  receipt: Receipt;
  customer: Customer;
}

export interface DaySummaryUser {
  id: number;
  code: string;
  full_name: string;
}

export interface DaySummary {
  business_date: Ymd;
  user_id: number | null;
  user_name: string;
  invoice_count: number;
  gross_sales: Cents;
  net_sales: Cents;
  cash_sales: Cents;
  credit_sales: Cents;
  returns: Cents;
  cheques: Cents;
  card: Cents;
  receipts_on_account: Cents;
  cash_receipts: Cents;
  expected_cash: Cents;
  available_users: DaySummaryUser[];
}

export interface DaySummaryRequest {
  date?: Ymd;
  user_id?: number;
}

export interface CashUpDenomination {
  value: Cents;
  count: number;
}

export interface CashUpDraft {
  business_date: Ymd;
  user_id: number;
  user_name: string;
  expected_cash: Cents;
  denominations: CashUpDenomination[];
  note: string;
}

export interface CashUp extends CashUpDraft {
  counted_cash: Cents;
  difference: Cents;
  approved_by: string | null;
  posted_at: Iso;
  client_request_id: string;
}

export interface CashUpCreateRequest {
  business_date?: Ymd;
  user_id?: number;
}

export interface CashUpPostRequest {
  draft: CashUpDraft;
  approval_token?: string;
  client_request_id: string;
}
