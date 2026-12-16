// Purchasing DTOs for slice 4 (F13). Shaped like the ts-rs output (PA-15).
import type { Bp, Cents, FieldError, Iso, Milli, Warning, Ymd } from './common';
import type { PrintKind } from './documents';

export type GrnStatus = 'DRAFT' | 'POSTED' | 'REVERSED';
export type GrnPaymentType = 'CREDIT' | 'CASH';
export type GrnExtraCostPayableTo = 'SUPPLIER' | 'OTHER' | 'CASH';

export interface GrnExtraCost {
  description: string;
  amount: Cents;
  payable_to: GrnExtraCostPayableTo;
}

export interface GrnLine {
  line_no: number;
  item_id: number;
  item_code: string;
  description: string;
  unit: string;
  qty: Milli;
  /** `null` without `items.view_cost` (SEC-009): a purchase cost. */
  supplier_price: Cents | null;
  /** `null` without `items.view_cost` (SEC-009). */
  discount_bp: Bp | null;
  unit_cost: Cents;
  landed_unit_cost: Cents;
  margin_bp: Bp;
  selling_price: Cents;
  previous_selling_price: Cents;
  update_price: boolean;
  value: Cents;
  label_qty: Milli;
}

export interface GrnTotals {
  gross: Cents;
  discount_total: Cents;
  net_total: Cents;
  extra_cost_total: Cents;
  tax_total: Cents;
  grand_total: Cents;
  qty_total: Milli;
  item_count: number;
}

export interface GrnDraft {
  draft_id: string;
  business_date: Ymd;
  supplier_id: number | null;
  supplier_name: string;
  supplier_invoice_no: string;
  supplier_invoice_date: Ymd;
  supplier_invoice_total: Cents | null;
  payment_type: GrnPaymentType;
  extra_costs: GrnExtraCost[];
  lines: GrnLine[];
  notes: string;
}

export interface Grn {
  id: number;
  number: string;
  status: GrnStatus;
  business_date: Ymd;
  supplier_id: number;
  supplier_name: string;
  supplier_invoice_no: string;
  supplier_invoice_date: Ymd;
  supplier_invoice_total: Cents | null;
  payment_type: GrnPaymentType;
  extra_costs: GrnExtraCost[];
  lines: GrnLine[];
  totals: GrnTotals;
  notes: string;
  posted_at: Iso;
  posted_by: string;
  client_request_id: string;
}

/** A draft in the GRN list, with the full draft so the list can resume it. */
export interface GrnListRow {
  id: number | null;
  draft_id: string | null;
  number: string;
  status: GrnStatus;
  business_date: Ymd;
  supplier_id: number | null;
  supplier_name: string;
  supplier_invoice_no: string;
  /** Not in the backend's register summary; present on a draft row, absent on a posted one. */
  supplier_invoice_date?: Ymd;
  /** Not in the backend's register summary; present on a draft row, absent on a posted one. */
  payment_type?: GrnPaymentType;
  grand_total: Cents;
  item_count: number;
  posted_at: Iso | null;
  posted_by: string | null;
  draft?: GrnDraft;
}

export interface GrnNewDraftRequest {
  client_request_id?: string;
}

export interface GrnSaveDraftRequest {
  draft: GrnDraft;
}

export interface SavedGrnDraft {
  draft_id: string;
  owner_user_id: number;
  owner_name: string;
  updated_at: Iso;
  draft: GrnDraft;
}

export interface GrnCalculateLineRequest {
  item_id?: number;
  supplier_price: Cents;
  discount_bp: Bp;
  margin_bp: Bp;
}

export interface GrnCalculateLineResult {
  unit_cost: Cents;
  selling_price: Cents;
  margin_bp: Bp;
}

export interface GrnValidateRequest {
  draft: GrnDraft;
  acknowledged_warnings?: string[];
}

export interface GrnValidateResult {
  lines: GrnLine[];
  totals: GrnTotals;
  warnings: Warning[];
  errors: FieldError[];
}

export interface GrnPostRequest {
  draft: GrnDraft;
  acknowledged_warnings: string[];
  client_request_id: string;
}

export interface GrnGetRequest {
  id?: number;
  number?: string;
}

export interface GrnSearchRequest {
  query?: string;
  supplier_id?: number;
  from?: Ymd;
  to?: Ymd;
  status?: GrnStatus;
  limit?: number;
}

export interface GrnPrintRequest {
  grn_id: number;
  kind?: PrintKind;
}
