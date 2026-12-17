// P1 prototype DTOs for slice 6 (F07, F08, F11, F14, F15, F19, F20, F21).
// Shaped like the ts-rs output we expect (plan §6, PA-15: snake_case, number for i64).
import type { Bp, Cents, FieldError, Iso, Milli, Warning, Ymd } from './common';
import type { InvoiceDraft, InvoiceLine } from './documents';
import type { AuditEntry, BackupInfo } from './auth';
import type { PrinterProfile } from './settings';
import type { Mechanic } from './master';

// ── F08 quotations ────────────────────────────────────────────────────────────

export type QuotationKind = 'QUOTE' | 'PROFORMA';
export type QuotationStatus = 'DRAFT' | 'ISSUED' | 'CONVERTED' | 'EXPIRED' | 'CANCELLED';

/** Quotation lines use the same shape as invoice lines so the LineGrid can be reused. */
export type QuotationLine = InvoiceLine;

export interface Quotation {
  id: number;
  number: string;
  kind: QuotationKind;
  revision: number;
  business_date: Ymd;
  valid_until: Ymd;
  status: QuotationStatus;
  customer_id: number | null;
  customer_name: string;
  customer_phone: string;
  salesperson_user_id: number;
  salesperson_name: string;
  mechanic_id: number | null;
  lines: QuotationLine[];
  gross: Cents;
  discount: Cents;
  net_total: Cents;
  notes: string;
  converted_invoice_id: number | null;
  created_at: Iso;
}

export interface QuotationDraft {
  /** The backend quotation this draft is (set once the draft is created; absent before that). */
  quotation_id?: number;
  kind: QuotationKind;
  business_date: Ymd;
  valid_until: Ymd;
  customer_id: number | null;
  customer_name: string;
  customer_phone: string;
  mechanic_id: number | null;
  lines: QuotationLine[];
  notes: string;
}

export interface QuotationTotals {
  gross: Cents;
  discount: Cents;
  net_total: Cents;
}

export interface QuotationValidateResult {
  lines: QuotationLine[];
  totals: QuotationTotals;
  errors: FieldError[];
}

export interface QuotationValidateRequest {
  draft: QuotationDraft;
}

export interface QuotationSaveRequest {
  draft: QuotationDraft;
  quotation_id?: number;
}

export interface QuotationListRequest {
  query?: string;
  status?: QuotationStatus;
  from?: Ymd;
  to?: Ymd;
  customer_id?: number;
  min_amount?: Cents;
  max_amount?: Cents;
  limit?: number;
}

export interface QuotationGetRequest {
  id?: number;
  number?: string;
}

export interface QuotationConvertRequest {
  id: number;
  /** Re-price stock lines at today's selling prices (needed for an expired quotation). */
  reprice?: boolean;
}

export interface QuotationConvertResult {
  quotation: Quotation;
  draft: InvoiceDraft;
}

// ── F07 sales returns ─────────────────────────────────────────────────────────

export type RefundMethod = 'CASH' | 'ACCOUNT' | 'EXCHANGE';
export type ReturnCondition = 'RESTOCK' | 'DAMAGED';
export type ReturnReason = 'WRONG_PART' | 'DEFECTIVE' | 'NOT_NEEDED' | 'WARRANTY' | 'OTHER';

export interface SalesReturnLine {
  line_no: number;
  original_line_no: number | null;
  /** The backend id of the invoice line this return line comes from (null without an invoice). */
  original_line_id: number | null;
  item_id: number;
  item_code: string;
  description: string;
  unit: string;
  sold_qty: Milli;
  already_returned: Milli;
  return_qty: Milli;
  unit_price: Cents;
  net_unit_price: Cents;
  amount: Cents;
  condition: ReturnCondition;
  unit_cost: Cents;
}

export interface SalesReturnDraft {
  /** The backend return id; the bridge needs it to save, validate and post the draft. */
  return_id: number | null;
  business_date: Ymd;
  original_invoice_id: number | null;
  original_invoice_no: string | null;
  customer_id: number | null;
  customer_name: string;
  reason: ReturnReason;
  note: string;
  refund_method: RefundMethod;
  lines: SalesReturnLine[];
}

export interface SalesReturn {
  id: number;
  number: string;
  business_date: Ymd;
  status: 'POSTED';
  original_invoice_id: number | null;
  original_invoice_no: string | null;
  customer_id: number | null;
  customer_name: string;
  reason: ReturnReason;
  note: string;
  refund_method: RefundMethod;
  refund_amount: Cents;
  net_total: Cents;
  cost_total: Cents;
  posted_at: Iso;
  posted_by: string;
  client_request_id: string;
  lines: SalesReturnLine[];
}

export interface SalesReturnFromInvoiceRequest {
  invoice_id: number;
}

export interface SalesReturnValidateRequest {
  draft: SalesReturnDraft;
}

export interface SalesReturnValidateResult {
  lines: SalesReturnLine[];
  net_total: Cents;
  cost_total: Cents;
  refund_amount: Cents;
  errors: FieldError[];
  warnings: Warning[];
}

export interface SalesReturnPostRequest {
  draft: SalesReturnDraft;
  client_request_id: string;
  /** Warnings the user confirmed. The bridge never acknowledges on the user's behalf. */
  acknowledged_warnings?: string[];
  approval_token?: string;
}

export interface SalesReturnListRequest {
  query?: string;
  from?: Ymd;
  to?: Ymd;
  limit?: number;
}

// ── F11 cheques ───────────────────────────────────────────────────────────────

export type ChequeDirection = 'IN' | 'OUT';
export type ChequeStatus =
  'RECEIVED' | 'PDC' | 'DEPOSITED' | 'CLEARED' | 'RETURNED' | 'ISSUED' | 'CANCELLED' | 'CLOSED';

export interface Cheque {
  id: number;
  direction: ChequeDirection;
  status: ChequeStatus;
  customer_id: number | null;
  customer_name: string | null;
  supplier_id: number | null;
  supplier_name: string | null;
  payee: string;
  bank: string;
  branch: string;
  cheque_no: string;
  cheque_date: Ymd;
  received_date: Ymd;
  amount: Cents;
  source_type: string;
  source_no: string;
  deposit_id: number | null;
  return_reason: string | null;
  charges: Cents;
  notes: string;
}

export type ChequeDueFilter = 'ALL' | 'TODAY' | 'OVERDUE' | 'NEXT7';

export interface ChequesSearchRequest {
  query?: string;
  status?: ChequeStatus;
  direction?: ChequeDirection;
  due?: ChequeDueFilter;
  party_id?: number;
  limit?: number;
}

export type ChequeAction = 'DEPOSIT' | 'CLEAR' | 'RETURN' | 'REDEPOSIT' | 'CLOSE' | 'ISSUED_CANCEL';

/** Why a deposited cheque bounced (F11-FR-006). */
export type ChequeReturnReason = 'INSUFFICIENT_FUNDS' | 'SIGNATURE' | 'STALE' | 'STOPPED' | 'OTHER';

/**
 * One cheque action. Fields apply to the actions named beside them; the bridge refuses a missing one
 * before it calls the backend.
 */
export interface ChequeActionRequest {
  cheque_id: number;
  action: ChequeAction;
  /** RETURN: a free note. CLOSE and ISSUED_CANCEL: the reason (required there). */
  reason?: string;
  /** DEPOSIT and REDEPOSIT: the bank account the cheque is banked into. */
  bank_account_id?: number;
  /** DEPOSIT: the other held cheques deposited with this one (a batch); default is this cheque only. */
  cheque_ids?: number[];
  /** DEPOSIT, REDEPOSIT and RETURN: the business date of the action; default today. */
  business_date?: Ymd;
  /** RETURN: why the cheque bounced (required). */
  return_reason?: ChequeReturnReason;
  /** RETURN: the charges the bank took, in cents. */
  charges?: Cents;
  /** RETURN: recover the amount and the charges from the customer; otherwise they are written off. */
  recover?: boolean;
  /**
   * DEPOSIT: the draft deposit to post. Sent back after the early-deposit approval is asked for (the
   * approval is for that deposit), so the retry posts the same draft and makes no second one.
   */
  deposit_id?: number;
  /** DEPOSIT of a cheque dated after the deposit day: the supervisor's approval token for `deposit_id`. */
  approval_token?: string;
}

/** A bank account the shop banks cheques and cash into (F16). */
export interface BankAccount {
  id: number;
  name: string;
  /** The bank of the account (reference `BANK`); absent in fixtures that predate F16 management. */
  bank_id?: number | null;
  bank_name: string | null;
  branch: string | null;
  account_no: string;
  gl_account_code: string;
  next_cheque_no: number | null;
  is_active: boolean;
  /** Optimistic concurrency token for updates (F16-FR-003). */
  row_version?: number;
}

export interface BankAccountsListRequest {
  include_inactive?: boolean;
}

// ── F15 mechanics and commission ──────────────────────────────────────────────

export type CommissionStatus = 'PENDING' | 'PAYABLE' | 'PAID' | 'REVERSED';

export interface CommissionEntry {
  id: number;
  mechanic_id: number;
  business_date: Ymd;
  source_type: string;
  source_no: string;
  description: string;
  base_amount: Cents;
  amount: Cents;
  status: CommissionStatus;
  /** The payment that settled the entry (PAID entries); null otherwise. */
  payment_id?: number | null;
  /** `ACCRUAL`, `RETURN`, `VOID`, `REASSIGN_OUT`, `REASSIGN_IN` or `TIER_ADJUST`. */
  kind?: string;
  /** The month a tier adjustment trues up (`YYYY-MM`). */
  tier_month?: string | null;
}

/** How a commission payment is made (F15-FR-030). The screen pays in cash, by bank transfer or by set-off. */
export type CommissionPaymentMethod = 'CASH' | 'BANK_TRANSFER' | 'SETOFF' | 'CHEQUE';

export interface CommissionPaymentView {
  id: number;
  number: string;
  business_date: Ymd;
  amount: Cents;
  method: CommissionPaymentMethod;
  reversed: boolean;
  reversal_reason: string | null;
}

export interface CommissionPayRequest {
  mechanic_id: number;
  method: CommissionPaymentMethod;
  cash_account_id: number | null;
  bank_account_id: number | null;
}

export interface CommissionTierSettleRequest {
  mechanic_id: number;
  /** The month to settle, `YYYY-MM`. It must have ended. */
  month: string;
}

export interface CommissionTierSettlementView {
  mechanic_id: number;
  month: string;
  sales_base: Cents;
  commission: Cents;
  provisional: Cents;
  adjustment: Cents;
}

export interface CommissionPaymentReverseRequest {
  payment_id: number;
  reason: string;
}

export interface MechanicSummary {
  mechanic: Mechanic;
  commission_earned: Cents;
  commission_paid: Cents;
  balance_due: Cents;
}

export interface MechanicCard {
  mechanic: Mechanic;
  period_from: Ymd;
  period_to: Ymd;
  attributed_sales: Cents;
  commission_earned: Cents;
  commission_paid: Cents;
  balance_due: Cents;
  entries: CommissionEntry[];
}

// ── F21 audit log ─────────────────────────────────────────────────────────────

export interface AuditFilter {
  query?: string;
  user_code?: string;
  action?: string;
  entity?: string;
  from?: Ymd;
  to?: Ymd;
}

export interface AuditPage {
  rows: AuditEntry[];
  total: number;
  limit: number;
  offset: number;
}

export interface AuditSearchRequest {
  filter: AuditFilter;
  limit?: number;
  offset?: number;
}

// ── F20 backup ────────────────────────────────────────────────────────────────

export interface BackupRunResult {
  info: BackupInfo;
  /** Warnings, for example a missing extra backup folder. The primary backup is still made. */
  warnings: string[];
}

// ── F14 labels ────────────────────────────────────────────────────────────────

export type LabelTemplateKind = 'DOT_MATRIX' | 'A4_SHEET' | 'THERMAL';

export interface LabelTemplate {
  id: number;
  name: string;
  kind: LabelTemplateKind;
  rows: number;
  columns: number;
  barcode: boolean;
  is_default: boolean;
  /** The stored layout (F14 §6), as the template editor shows it. */
  layout: Record<string, unknown>;
  /** Bumped when the name or the layout changes (F19-FR-007). */
  version: number;
}

/** Where a label sheet's lines come from (F14-FR-001). */
export type LabelSource =
  | { kind: 'GRN'; id: number }
  | { kind: 'STOCK_COUNT'; id: number }
  | { kind: 'PRICE_CHANGE'; from: string; to: string }
  | { kind: 'ITEM'; id: number; qty: number };

/**
 * One label line of a sheet. The price and barcode codes are not sent by the backend (its renderer
 * builds them), so the bridge leaves them out; a sheet that has `render` is shown from that instead.
 */
export interface LabelItem {
  item_id: number;
  code: string;
  description: string;
  price: Cents;
  cost: Cents | null;
  barcode?: string;
  price_code?: string;
  cost_code?: string | null;
  qty: number;
}

/** A label sheet as the printer gets it: fixed-width text (dot-matrix, thermal) or an SVG page (A4). */
export interface LabelRender {
  format: 'TEXT' | 'SVG' | 'PDF';
  content: string;
  pages: number;
}

export interface LabelSheetPreview {
  template: LabelTemplate;
  source: LabelSource;
  /** The source as people name it: a GRN number and supplier, a count number, a period, an item code. */
  source_label: string;
  start_position: number;
  columns: number;
  labels: LabelItem[];
  /** The rendered sheet from the backend (the bridge sends it). Absent in the prototype mock. */
  render?: LabelRender | null;
}

export interface LabelsSheetRequest {
  source: LabelSource;
  template_id?: number;
  start_position?: number;
}

export interface LabelsSheetPrintRequest {
  source: LabelSource;
  template_id: number;
  start_position: number;
}

export interface LabelsPrintResult {
  job_id: number;
  printed_labels: number;
  printed_at: Iso;
}

/** Create (`id` null) or update a template (F19-FR-007). The layout is checked by the backend. */
export interface LabelTemplateSaveRequest {
  id: number | null;
  name: string;
  kind: LabelTemplateKind;
  layout: Record<string, unknown>;
  is_default: boolean;
}

/** A coded amount read back in rupees (F14-FR-008). */
export interface LabelDecodeResult {
  amount: number;
  text: string;
}

/** A posted stock count that can make a label job (F14-FR-001). */
export interface LabelCountOption {
  id: number;
  number: string;
  business_date: string;
}

// ── F19 printers and templates ────────────────────────────────────────────────

export interface DocumentPrinterMap {
  doc_type: string;
  printer_profile_id: number;
  copies: number;
}

export interface DocumentTemplate {
  id: number;
  doc_type: string;
  printer_kind: 'DOT_MATRIX' | 'THERMAL' | 'A4' | 'A5' | 'PDF';
  name: string;
  version: number;
  is_default: boolean;
  is_builtin?: boolean;
  /** The template options (F19-FR-007); the backend validates every key. */
  source?: DocumentTemplateSource;
}

/** The fields a template can show or hide (F19-FR-007). */
export type TemplateShowFlag =
  'customer_address' | 'cashier' | 'make' | 'signature_lines' | 'page_numbers';

/** The options a document template is saved with: only the keys the editor sets. */
export interface DocumentTemplateSource {
  columns?: number;
  lines_per_page?: number;
  footer?: string;
  show?: Partial<Record<TemplateShowFlag, boolean>>;
}

/** Create a template family (no `id`) or save a new version of one (`id`). */
export interface TemplateSaveRequest {
  id: number | null;
  doc_type: string;
  printer_kind: DocumentTemplate['printer_kind'];
  name: string;
  source: DocumentTemplateSource;
  is_default: boolean;
}

/** One line of the print log (F19-FR-009). */
export interface PrintLogRow {
  id: number;
  doc_type: string;
  doc_id: number | null;
  template_id: number | null;
  template_version: number | null;
  printer_profile_id: number | null;
  user_id: number | null;
  copy_no: number;
  is_reprint: boolean;
  printed_at: string;
  status: 'OK' | 'FAILED' | string;
  error: string | null;
}

export interface PrinterSetup {
  profiles: PrinterProfile[];
  mappings: DocumentPrinterMap[];
  templates: DocumentTemplate[];
  sample_invoice_id: number | null;
  sample_grn_id: number | null;
}

export type { Bp, Cents, Milli };
