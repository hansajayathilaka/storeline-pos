// Document DTOs used from slice 2 onwards (plan §6). Declared now so the contract is stable.
import type { Bp, Cents, Iso, Milli, Ymd, Warning, FieldError } from './common';

export interface InvoiceLine {
  line_no: number;
  item_id: number;
  item_code: string;
  description: string;
  qty: Milli;
  unit: string;
  unit_price: Cents;
  discount_bp: Bp;
  discount_amount: Cents;
  net_unit_price: Cents;
  amount: Cents;
  cost_amount?: Cents;
  approval_token?: string;
}

export interface Tender {
  kind: 'CASH' | 'CHEQUE' | 'CARD' | 'ON_ACCOUNT';
  amount: Cents;
  reference?: string;
  cheque?: { bank: string; branch: string; cheque_no: string; cheque_date: Ymd };
}

export interface InvoiceDraft {
  draft_id: string;
  business_date: Ymd;
  customer_id: number | null;
  customer_name: string;
  customer_phone: string;
  salesperson_user_id: number;
  mechanic_id: number | null;
  vehicle_no: string;
  invoice_discount_bp: Bp;
  invoice_discount_amount: Cents;
  lines: InvoiceLine[];
  tenders: Tender[];
  notes: string;
}

export interface InvoiceTotals {
  gross: Cents;
  line_discount_total: Cents;
  invoice_discount: Cents;
  tax_total: Cents;
  rounding: Cents;
  net_total: Cents;
  paid_total: Cents;
  on_account: Cents;
  change_given: Cents;
  item_count: number;
  qty_total: Milli;
  cost_total?: Cents;
  profit?: Cents;
  margin_bp?: Bp;
}

export interface SalesInvoice extends Omit<InvoiceDraft, 'draft_id'> {
  id: number;
  number: string;
  status: 'POSTED' | 'VOID';
  totals: InvoiceTotals;
  printed_count: number;
  posted_at: Iso;
  posted_by: string;
  approved_by: string | null;
  void_reason: string | null;
  client_request_id: string;
}

export interface GrnLine {
  line_no: number;
  item_id: number;
  qty: Milli;
  supplier_price: Cents;
  discount_bp: Bp;
  unit_cost: Cents;
  landed_unit_cost: Cents;
  margin_bp: Bp;
  selling_price: Cents;
  previous_selling_price: Cents;
  update_price: boolean;
  value: Cents;
  label_qty: Milli;
}

export interface ReportResult {
  columns: { key: string; label: string; align?: 'left' | 'right' }[];
  rows: Record<string, string | number>[];
  totals: Record<string, string | number>;
}

export type { Warning, FieldError };

/** A parked draft together with who owns it (managers see everyone's, F06-FR-010). */
export interface SavedDraft {
  draft_id: string;
  owner_user_id: number;
  owner_name: string;
  updated_at: Iso;
  draft: InvoiceDraft;
}

export interface InvoiceNewDraftRequest {
  client_request_id?: string;
}

export interface InvoiceSaveDraftRequest {
  draft: InvoiceDraft;
}

export interface InvoiceValidateRequest {
  draft: InvoiceDraft;
  acknowledged_warnings?: string[];
}

/** Prototype extension: line amounts are recalculated by the backend so the UI holds no pricing rules. */
export interface InvoiceValidateResult {
  lines: InvoiceLine[];
  totals: InvoiceTotals;
  warnings: Warning[];
  errors: FieldError[];
}

export interface InvoicePostRequest {
  draft: InvoiceDraft;
  acknowledged_warnings: string[];
  client_request_id: string;
  approval_token?: string;
}

export interface InvoiceGetRequest {
  id?: number;
  number?: string;
}

export interface InvoiceSearchRequest {
  query?: string;
  date?: Ymd;
  /** Inclusive business-date range (F06-FR-034). */
  from?: Ymd;
  to?: Ymd;
  customer_id?: number;
  status?: 'POSTED' | 'VOID';
  min_amount?: Cents;
  max_amount?: Cents;
  limit?: number;
}

export interface InvoiceVoidRequest {
  invoice_id: number;
  reason: string;
  client_request_id: string;
}

export type PrintKind = 'DOT_MATRIX' | 'THERMAL';

export interface PrintPreviewRequest {
  doc_type: 'SALES_INVOICE';
  doc_id: number;
  kind?: PrintKind;
}

export interface SalesInvoicePrintRequest {
  invoice_id: number;
  kind?: PrintKind;
  copies?: number;
}

export interface PrintPreviewResult {
  doc_type: 'SALES_INVOICE';
  doc_id: number;
  doc_no: string;
  kind: PrintKind;
  columns: number;
  title: string;
  copy_label: string | null;
  lines: string[];
  prototype: boolean;
}
