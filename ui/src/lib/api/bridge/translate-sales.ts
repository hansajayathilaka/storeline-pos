// Pure translations for F06 counter sales and F07 sales returns. The UI holds the whole invoice (or
// return) and sends it on every call; the backend keeps the draft in its own table, so the draft id
// carries the backend id:
//   `inv-<id>`  a backend invoice (a draft until it is posted, then a posted or voided invoice)
//   `ret-<id>`  a backend sales return; the UI carries it as `return_id`
// The routes (routes.ts) make the calls; this file only builds and reads the shapes.
import type { BackendRequest, BackendResponse } from './backend';
import type { Bp, Cents, FieldError, Iso, Warning, Ymd } from '../contract/common';
import type {
  InvoiceDraft,
  InvoiceLine,
  InvoiceSearchRequest,
  InvoiceTotals,
  PrintKind,
  PrintPreviewResult,
  SalesInvoice,
  SavedDraft,
  Tender,
} from '../contract/documents';
import type {
  SalesReturn,
  SalesReturnDraft,
  SalesReturnLine,
  SalesReturnValidateResult,
} from '../contract/p1';
import { fieldFault } from './backend';

type BInv = BackendResponse<'sales_invoice_get'>;
type BLine = BInv['lines'][number];
type BTender = BInv['tenders'][number];
type BTotals = BackendResponse<'sales_invoice_validate'>['totals'];
type BReturn = BackendResponse<'sales_return_get'>;
type BReturnLine = BReturn['lines'][number];
type BSaveLine = BackendRequest<'sales_invoice_save_draft'>['lines'][number];
type BSaveHeader = BackendRequest<'sales_invoice_save_draft'>['header'];
type BTenderIn = BackendRequest<'sales_invoice_save_draft'>['tenders'][number];

/** A backend invoice id from a UI draft id (`inv-<id>`), or a field fault when the draft has none. */
export function invoiceIdOf(draftId: string): number {
  const m = /^inv-(\d+)$/.exec(draftId);
  if (!m) throw fieldFault('draft_id', 'The invoice draft is not known to the server.');
  return Number(m[1]);
}

export function invoiceDraftId(id: number): string {
  return `inv-${id}`;
}

/**
 * The backend takes a discount in cents or in basis points, never both. The UI draft carries both
 * (the basis points when the cashier typed a percent). A percent wins; otherwise the cents are sent.
 */
export function discountInput(
  bp: Bp,
  amount: Cents,
): { discount_bp: Bp } | { discount_amount: Cents } {
  return bp > 0 ? { discount_bp: bp } : { discount_amount: amount };
}

export function invoiceDiscountInput(
  bp: Bp,
  amount: Cents,
): { invoice_discount_bp: Bp } | { invoice_discount: Cents } {
  return bp > 0 ? { invoice_discount_bp: bp } : { invoice_discount: amount };
}

export function lineFromBackend(l: BLine): InvoiceLine {
  return {
    line_no: l.line_no,
    item_id: l.item_id,
    item_code: l.item_code,
    description: l.description,
    qty: l.qty,
    unit: l.unit,
    unit_price: l.unit_price,
    discount_bp: l.discount_bp,
    discount_amount: l.discount_amount,
    net_unit_price: l.net_unit_price,
    amount: l.amount,
    // Null without `items.view_cost` (SEC-009): the field is left out, not read as 0.
    ...(l.cost_amount !== null ? { cost_amount: l.cost_amount } : {}),
  };
}

export function lineToBackend(l: InvoiceLine): BSaveLine {
  return {
    item_id: l.item_id,
    description: l.description,
    qty: l.qty,
    unit_price: l.unit_price,
    ...discountInput(l.discount_bp, l.discount_amount),
  };
}

/** The header the backend stores. A walk-in sale sends the typed name and phone; a customer sale sends the id. */
export function headerToBackend(d: InvoiceDraft): BSaveHeader {
  const customer =
    d.customer_id !== null
      ? { customer_id: d.customer_id }
      : {
          ...(d.customer_name.trim() !== '' ? { customer_name: d.customer_name.trim() } : {}),
          ...(d.customer_phone.trim() !== '' ? { customer_phone: d.customer_phone.trim() } : {}),
        };
  return {
    ...customer,
    salesperson_user_id: d.salesperson_user_id,
    ...(d.mechanic_id !== null ? { mechanic_id: d.mechanic_id } : {}),
    ...(d.vehicle_no.trim() !== '' ? { vehicle_no: d.vehicle_no.trim() } : {}),
    notes: d.notes,
    ...invoiceDiscountInput(d.invoice_discount_bp, d.invoice_discount_amount),
  };
}

/** A tender as the backend takes it. `bankId` resolves the cheque's bank name (the caller checks it). */
export function tenderToBackend(t: Tender, bankId: number | undefined): BTenderIn {
  if (t.kind === 'CHEQUE') {
    if (!t.cheque || bankId === undefined) {
      throw fieldFault('tenders', 'A cheque payment needs its bank, branch, number and date.');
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

function tenderFromBackend(t: BTender): Tender {
  // The backend tender has the cheque number and date only; the bank and branch are not kept on it.
  // A resumed cheque tender therefore has no bank name, and saving it asks for one (see tenderToBackend).
  return {
    kind: t.kind,
    amount: t.amount,
    ...(t.reference !== null ? { reference: t.reference } : {}),
    ...(t.cheque_no !== null && t.cheque_date !== null
      ? { cheque: { bank: '', branch: '', cheque_no: t.cheque_no, cheque_date: t.cheque_date } }
      : {}),
  };
}

export function totalsFromValidate(t: BTotals): InvoiceTotals {
  return {
    gross: t.gross,
    line_discount_total: t.line_discount_total,
    invoice_discount: t.invoice_discount,
    tax_total: t.tax_total,
    rounding: t.rounding,
    net_total: t.net_total,
    paid_total: t.paid_total,
    on_account: t.on_account,
    change_given: t.change_given,
    item_count: t.item_count,
    qty_total: t.qty_count,
    ...(t.cost_estimate !== null ? { cost_total: t.cost_estimate } : {}),
    ...(t.profit_estimate !== null ? { profit: t.profit_estimate } : {}),
    ...(t.margin_bp !== null ? { margin_bp: t.margin_bp } : {}),
  };
}

/** Totals of a stored invoice. The detail has no item count or quantity: both come from the lines. */
function totalsFromDetail(d: BInv, lines: InvoiceLine[]): InvoiceTotals {
  return {
    gross: d.gross,
    line_discount_total: d.line_discount_total,
    invoice_discount: d.invoice_discount,
    tax_total: d.tax_total,
    rounding: d.rounding,
    net_total: d.net_total,
    paid_total: d.paid_total,
    on_account: d.on_account,
    change_given: d.change_given,
    item_count: lines.length,
    qty_total: lines.reduce((sum, l) => sum + l.qty, 0),
    ...(d.cost_total !== null ? { cost_total: d.cost_total } : {}),
  };
}

/** The UI draft of a stored invoice. The percent is not on the detail; the cents are the figure kept. */
export function draftFromBackend(d: BInv): InvoiceDraft {
  return {
    draft_id: invoiceDraftId(d.id),
    business_date: d.business_date,
    customer_id: d.customer_id,
    customer_name: d.customer_name ?? '',
    customer_phone: d.customer_phone ?? '',
    salesperson_user_id: d.salesperson_user_id,
    mechanic_id: d.mechanic_id,
    vehicle_no: d.vehicle_no ?? '',
    invoice_discount_bp: 0,
    invoice_discount_amount: d.invoice_discount,
    lines: d.lines.map(lineFromBackend),
    tenders: d.tenders.map(tenderFromBackend),
    notes: d.notes ?? '',
  };
}

/** A posted or voided invoice as the UI reads it. The detail has no posted-by name or request id. */
export function invoiceFromBackend(d: BInv): SalesInvoice {
  const lines = d.lines.map(lineFromBackend);
  return {
    business_date: d.business_date,
    customer_id: d.customer_id,
    customer_name: d.customer_name ?? '',
    customer_phone: d.customer_phone ?? '',
    salesperson_user_id: d.salesperson_user_id,
    mechanic_id: d.mechanic_id,
    vehicle_no: d.vehicle_no ?? '',
    invoice_discount_bp: 0,
    invoice_discount_amount: d.invoice_discount,
    lines,
    tenders: d.tenders.map(tenderFromBackend),
    notes: d.notes ?? '',
    id: d.id,
    number: d.number ?? '',
    status: d.status === 'VOID' ? 'VOID' : 'POSTED',
    totals: totalsFromDetail(d, lines),
    printed_count: d.printed_count,
    posted_at: d.posted_at ?? '',
    posted_by: '',
    approved_by: null,
    void_reason: d.void_reason,
    client_request_id: '',
  };
}

export function savedDraftFromBackend(d: BInv, updatedAt: Iso): SavedDraft {
  return {
    draft_id: invoiceDraftId(d.id),
    owner_user_id: d.salesperson_user_id,
    owner_name: d.salesperson_name,
    updated_at: updatedAt,
    draft: draftFromBackend(d),
  };
}

export function validateResult(
  saved: BInv,
  res: BackendResponse<'sales_invoice_validate'>,
): { lines: InvoiceLine[]; totals: InvoiceTotals; warnings: Warning[]; errors: FieldError[] } {
  return {
    lines: saved.lines.map(lineFromBackend),
    totals: totalsFromValidate(res.totals),
    warnings: res.warnings,
    errors: res.errors,
  };
}

/** The approval token key the backend checks for each approvable error (F06-FR-007, F05-FR-003). */
export const APPROVAL_FOR_ERROR: Record<string, 'price' | 'discount' | 'stock'> = {
  PRICE_BELOW_COST: 'price',
  DISCOUNT_ABOVE_MAX: 'discount',
  NEGATIVE_STOCK_BLOCKED: 'stock',
};

export type ApprovalKind = 'price' | 'discount' | 'stock';

/**
 * Which approval a single UI approval token clears. The backend has one token per rule, so a token
 * is only meaningful for the one rule the validation reports; two or more rules need separate tokens
 * (the screen cannot give them yet), so the post is refused rather than guessing.
 */
export function approvalKindFor(errors: FieldError[]): ApprovalKind | null | 'MANY' {
  const kinds = new Set<ApprovalKind>();
  for (const e of errors) {
    const kind = APPROVAL_FOR_ERROR[e.code];
    if (kind) kinds.add(kind);
  }
  if (kinds.size === 0) return null;
  if (kinds.size === 1) return [...kinds][0] ?? null;
  return 'MANY';
}

export function approvalTokenField(
  kind: ApprovalKind,
  token: string,
): Partial<
  Record<'price_approval_token' | 'discount_approval_token' | 'stock_approval_token', string>
> {
  if (kind === 'price') return { price_approval_token: token };
  if (kind === 'discount') return { discount_approval_token: token };
  return { stock_approval_token: token };
}

export function invoiceSearchToBackend(
  req: InvoiceSearchRequest,
): BackendRequest<'sales_invoice_search'> {
  const query = req.query?.trim() ?? '';
  // The backend searches by invoice number only; a typed query is matched against the number.
  const from = req.date ?? req.from;
  const to = req.date ?? req.to;
  return {
    ...(query !== '' ? { number: query } : {}),
    ...(from !== undefined ? { from } : {}),
    ...(to !== undefined ? { to } : {}),
    ...(req.customer_id !== undefined ? { customer_id: req.customer_id } : {}),
    ...(req.min_amount !== undefined ? { amount_min: req.min_amount } : {}),
    ...(req.max_amount !== undefined ? { amount_max: req.max_amount } : {}),
    ...(req.status !== undefined ? { status: req.status } : {}),
    ...(req.limit !== undefined ? { limit: req.limit } : {}),
  };
}

/** A printed document (plain text lines) as the UI print preview reads it. */
export function printPreviewFromText(
  doc: BackendResponse<'sales_invoice_print'>,
  invoiceId: number,
  number: string,
  kind: PrintKind,
): PrintPreviewResult {
  const lines = doc.content.replace(/\r?\n$/, '').split('\n');
  return {
    doc_type: 'SALES_INVOICE',
    doc_id: invoiceId,
    doc_no: number,
    kind,
    columns: lines.reduce((widest, l) => Math.max(widest, l.length), 0),
    title: 'Sales invoice',
    copy_label: doc.copy_no > 1 ? `Copy ${doc.copy_no}` : null,
    lines,
    prototype: false,
  };
}

// ── F07 sales returns ──────────────────────────────────────────────────────────

/** A return line as the UI reads it. `units` maps the item id to its unit (the return has no unit). */
export function returnLineFromBackend(l: BReturnLine, units: Map<number, string>): SalesReturnLine {
  return {
    line_no: l.line_no,
    // The backend return line does not carry the invoice's own line number; the id is what it keeps.
    original_line_no: null,
    original_line_id: l.original_line_id,
    item_id: l.item_id,
    item_code: l.item_code ?? '',
    description: l.description,
    unit: units.get(l.item_id) ?? '',
    sold_qty: l.sold_qty ?? 0,
    already_returned: l.returned_before ?? 0,
    return_qty: l.qty,
    unit_price: l.unit_price,
    net_unit_price: l.net_unit_price,
    amount: l.amount,
    condition: l.condition,
    // Null without `items.view_cost`; read as 0 as the GRN lines do.
    unit_cost: l.unit_cost ?? 0,
  };
}

export function returnDraftFromBackend(d: BReturn, units: Map<number, string>): SalesReturnDraft {
  return {
    return_id: d.id,
    business_date: d.business_date,
    original_invoice_id: d.original_invoice_id,
    original_invoice_no: d.original_invoice_number,
    customer_id: d.customer_id,
    customer_name: d.customer_name ?? '',
    // A return with no reason yet reads as OTHER; the screen asks for one before posting.
    reason: d.reason_code ?? 'OTHER',
    note: d.reason_note ?? '',
    refund_method: d.refund_method,
    lines: d.lines.map((l) => returnLineFromBackend(l, units)),
  };
}

export function returnFromBackend(d: BReturn, units: Map<number, string>): SalesReturn {
  const lines = d.lines.map((l) => returnLineFromBackend(l, units));
  return {
    id: d.id,
    number: d.number ?? '',
    business_date: d.business_date,
    status: 'POSTED',
    original_invoice_id: d.original_invoice_id,
    original_invoice_no: d.original_invoice_number,
    customer_id: d.customer_id,
    customer_name: d.customer_name ?? '',
    reason: d.reason_code ?? 'OTHER',
    note: d.reason_note ?? '',
    refund_method: d.refund_method,
    refund_amount: d.net_total,
    net_total: d.net_total,
    cost_total: d.cost_total ?? 0,
    posted_at: d.posted_at ?? '',
    posted_by: '',
    client_request_id: '',
    lines,
  };
}

/**
 * The save request for a return with an invoice: each line names the invoice line it comes from, and
 * the backend takes the item and the price from that line. The customer is kept from the invoice.
 */
export function returnSaveRequest(
  draft: SalesReturnDraft,
  returnId: number,
): BackendRequest<'sales_return_save_draft'> {
  return {
    return_id: returnId,
    business_date: draft.business_date,
    reason_code: draft.reason,
    reason_note: draft.note,
    refund_method: draft.refund_method,
    lines: draft.lines.map((l) => {
      if (l.original_line_id === null) {
        throw fieldFault('lines', 'A return line must come from an invoice line.');
      }
      return {
        original_line_id: l.original_line_id,
        qty: l.return_qty,
        condition: l.condition,
      };
    }),
  };
}

export function returnValidateResult(
  saved: BReturn,
  res: BackendResponse<'sales_return_validate'>,
  units: Map<number, string>,
): SalesReturnValidateResult {
  return {
    lines: saved.lines.map((l) => returnLineFromBackend(l, units)),
    net_total: res.net_total,
    cost_total: res.cost_total ?? 0,
    // The value handed back to the customer is the net total (F07 §8).
    refund_amount: res.net_total,
    errors: res.errors,
    warnings: res.warnings,
  };
}

export function returnSearchToBackend(req: {
  query?: string;
  from?: Ymd;
  to?: Ymd;
  limit?: number;
}): BackendRequest<'sales_return_search'> {
  const query = req.query?.trim() ?? '';
  return {
    ...(query !== '' ? { number: query } : {}),
    ...(req.from !== undefined ? { from: req.from } : {}),
    ...(req.to !== undefined ? { to: req.to } : {}),
    ...(req.limit !== undefined ? { limit: req.limit } : {}),
  };
}
