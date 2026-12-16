// Pure translations for F08 quotations and proforma invoices. The screen holds the whole quotation
// draft and sends it on every save; the backend keeps the quotation in its own table. The draft
// carries the backend id as `quotation_id` once it exists (quotation_new_draft creates it), so a save
// updates that quotation and never a second one. The routes (routes.ts) make the calls; this file
// only builds and reads the shapes.
//
// Notes on the shapes:
//   - A quotation line always references a stock item in this build, so `item_id` is never absent.
//     A backend line with no item (a typed line from another client) reads as `item_id` 0.
//   - Validation warnings (price floor, stock) are information only (F08-BR-002). The UI contract has
//     no field for them yet, so they are not shown; the errors are.
//   - A quotation list row carries no lines and no creation time; the list does not show them.
import type { BackendRequest, BackendResponse } from './backend';
import type {
  Quotation,
  QuotationConvertRequest,
  QuotationConvertResult,
  QuotationDraft,
  QuotationLine,
  QuotationListRequest,
  QuotationValidateResult,
} from '../contract/p1';
import type { InvoiceLine } from '../contract/documents';
import { discountInput, draftFromBackend as invoiceDraftFromBackend } from './translate-sales';

type BQuote = BackendResponse<'quotation_get'>;
type BQLine = BQuote['lines'][number];
type BListRow = BackendResponse<'quotation_list'>['rows'][number];
type BValidate = BackendResponse<'quotation_validate'>;
type BConvert = BackendResponse<'quotation_convert_to_invoice'>;
type BHeader = BackendRequest<'quotation_save'>['header'];
type BLineIn = BackendRequest<'quotation_save'>['lines'][number];

/** The backend quotation id of a UI draft: the explicit id, else the id the draft already carries. */
export function quotationIdOf(draft: QuotationDraft, explicit?: number): number | undefined {
  return explicit ?? draft.quotation_id;
}

/** A stored line as the LineGrid reads it. */
export function lineFromBackend(l: BQLine): QuotationLine {
  const line: InvoiceLine = {
    line_no: l.line_no,
    item_id: l.item_id ?? 0,
    item_code: l.item_code ?? '',
    description: l.description,
    qty: l.qty,
    unit: l.unit ?? '',
    unit_price: l.unit_price,
    discount_bp: l.discount_bp,
    discount_amount: l.discount_amount,
    net_unit_price: l.net_unit_price,
    amount: l.amount,
  };
  return line;
}

/** A UI line as the backend takes it. A percent discount wins over an amount (F06-BR-001). */
export function lineToBackend(l: QuotationLine): BLineIn {
  return {
    item_id: l.item_id,
    description: l.description,
    qty: l.qty,
    unit_price: l.unit_price,
    ...discountInput(l.discount_bp, l.discount_amount),
  };
}

/**
 * The header the backend stores. A chosen customer supplies the name, address and phone; a walk-in
 * sends the typed name (the default "Walk-in" is not sent) and phone.
 */
export function headerToBackend(d: QuotationDraft): BHeader {
  const walkIn = d.customer_name.trim() === '' || d.customer_name === 'Walk-in';
  return {
    kind: d.kind,
    business_date: d.business_date,
    valid_until: d.valid_until,
    ...(d.customer_id !== null
      ? { customer_id: d.customer_id }
      : walkIn
        ? {}
        : { customer_name: d.customer_name }),
    ...(d.customer_id === null && d.customer_phone.trim() !== ''
      ? { customer_phone: d.customer_phone }
      : {}),
    ...(d.mechanic_id !== null ? { mechanic_id: d.mechanic_id } : {}),
    ...(d.notes.trim() !== '' ? { notes: d.notes } : {}),
  };
}

/** The draft the screen edits, from a backend quotation. */
export function draftFromQuotation(q: BQuote): QuotationDraft {
  return {
    quotation_id: q.id,
    kind: q.kind,
    business_date: q.business_date,
    valid_until: q.valid_until,
    customer_id: q.customer_id,
    customer_name: q.customer_name,
    customer_phone: q.customer_phone,
    mechanic_id: q.mechanic_id,
    lines: q.lines.map(lineFromBackend),
    notes: q.notes,
  };
}

/** A new empty draft, from `quotation_new_draft`. */
export function newDraftFromBackend(q: BQuote): QuotationDraft {
  return { ...draftFromQuotation(q), customer_name: 'Walk-in' };
}

/** A quotation as the UI reads it (the detail, with its lines). */
export function quotationFromBackend(q: BQuote): Quotation {
  return {
    id: q.id,
    number: q.number ?? '',
    kind: q.kind,
    revision: q.revision,
    business_date: q.business_date,
    valid_until: q.valid_until,
    status: q.status,
    customer_id: q.customer_id,
    customer_name: q.customer_name,
    customer_phone: q.customer_phone,
    salesperson_user_id: q.salesperson_user_id,
    salesperson_name: q.salesperson_name,
    mechanic_id: q.mechanic_id,
    lines: q.lines.map(lineFromBackend),
    gross: q.gross,
    discount: q.discount,
    net_total: q.net_total,
    notes: q.notes,
    converted_invoice_id: q.invoice_ids[0] ?? null,
    created_at: '',
  };
}

/** A list row as the UI reads it. The list carries no lines, notes or phone. */
export function summaryFromBackend(r: BListRow): Quotation {
  return {
    id: r.id,
    number: r.number ?? '',
    kind: r.kind,
    revision: r.revision,
    business_date: r.business_date,
    valid_until: r.valid_until,
    status: r.status,
    customer_id: null,
    customer_name: r.customer_name,
    customer_phone: '',
    salesperson_user_id: r.salesperson_user_id,
    salesperson_name: '',
    mechanic_id: null,
    lines: [],
    gross: r.net_total,
    discount: 0,
    net_total: r.net_total,
    notes: '',
    converted_invoice_id: null,
    created_at: '',
  };
}

/** The validation result: the priced lines, the totals and the errors. */
export function validateResult(res: BValidate): QuotationValidateResult {
  return {
    lines: res.lines.map(lineFromBackend),
    totals: {
      gross: res.totals.gross,
      discount: res.totals.discount,
      net_total: res.totals.net_total,
    },
    errors: res.errors,
  };
}

/** The validation request for a draft (the whole draft, nothing saved). */
export function validateRequest(d: QuotationDraft): BackendRequest<'quotation_validate'> {
  return { header: headerToBackend(d), lines: d.lines.map(lineToBackend) };
}

/** The save request: header and lines of the quotation `quotationId`. */
export function saveRequest(
  quotationId: number,
  d: QuotationDraft,
): BackendRequest<'quotation_save'> {
  return {
    quotation_id: quotationId,
    header: headerToBackend(d),
    lines: d.lines.map(lineToBackend),
  };
}

/** The list filters the backend takes. Blank or absent filters are left out. */
export function listToBackend(req: QuotationListRequest): BackendRequest<'quotation_list'> {
  const out: BackendRequest<'quotation_list'> = {};
  if (req.query !== undefined && req.query.trim() !== '') out.query = req.query.trim();
  if (req.status !== undefined) out.status = req.status;
  if (req.from !== undefined && req.from !== '') out.from = req.from;
  if (req.to !== undefined && req.to !== '') out.to = req.to;
  if (req.customer_id !== undefined) out.customer_id = req.customer_id;
  if (req.min_amount !== undefined) out.min_amount = req.min_amount;
  if (req.max_amount !== undefined) out.max_amount = req.max_amount;
  if (req.limit !== undefined) out.limit = req.limit;
  return out;
}

/** The convert request: the quotation id and whether to re-price at today's prices. */
export function convertRequest(
  req: QuotationConvertRequest,
): Pick<BackendRequest<'quotation_convert_to_invoice'>, 'quotation_id' | 'reprice'> {
  return { quotation_id: req.id, reprice: req.reprice ?? false };
}

/** The converted quotation and the invoice draft it opened. */
export function convertResult(res: BConvert): QuotationConvertResult {
  return {
    quotation: quotationFromBackend(res.quotation),
    draft: invoiceDraftFromBackend(res.invoice),
  };
}
