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
