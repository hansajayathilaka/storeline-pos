// Pure translations for F13 purchasing (GRN): drafts, lines, totals, validation, posting, the
// search list and printing. The UI holds the whole GRN draft and sends it on every call. The
// backend keeps a draft in its own table, so `draft_id` links the two:
//   `new-<request id>`  a draft the backend has not seen yet (no supplier chosen when it was made)
//   `grn-<id>`          a backend GRN, draft or posted
// The routes (routes.ts) do the calls; this file only builds and reads the shapes.
import type { BackendRequest, BackendResponse } from './backend';
import type { PrintKind, PrintPreviewResult } from '../contract/documents';
import type { FieldError, Ymd } from '../contract/common';
import type {
  Grn,
  GrnDraft,
  GrnExtraCost,
  GrnLine,
  GrnListRow,
  GrnSearchRequest,
  GrnTotals,
  GrnValidateResult,
  SavedGrnDraft,
} from '../contract/purchasing';

type BGrn = BackendResponse<'grn_get'>;
type BGrnLine = BGrn['lines'][number];
type BGrnExtra = BGrn['extra_costs'][number];
type BGrnTotals = BGrn['totals'];
type BSummary = BackendResponse<'grn_search'>['rows'][number];

/** Where a UI draft lives in the backend, or that it has no backend draft yet. */
export type DraftRef = { kind: 'backend'; id: number } | { kind: 'new'; requestId: string };

export function parseDraftId(draftId: string): DraftRef | null {
  const backend = /^grn-(\d+)$/.exec(draftId);
  if (backend) return { kind: 'backend', id: Number(backend[1]) };
  const fresh = /^new-(.+)$/.exec(draftId);
  if (fresh) return { kind: 'new', requestId: fresh[1] ?? '' };
  return null;
}

export function newDraftId(requestId: string): string {
  return `new-${requestId}`;
}

/**
 * The request id for the backend `grn_new_draft` call. The screen sends one request id for the
 * draft and again for posting; the backend keys idempotency by id alone, so the draft's key is
 * prefixed to keep the two apart.
 */
export function draftCreateRequestId(requestId: string): string {
  return `draft-${requestId}`;
}

/** A blank draft on the UI side, dated as the session's business date. No backend call yet. */
export function newLocalDraft(requestId: string, businessDate: Ymd): GrnDraft {
  return {
    draft_id: newDraftId(requestId),
    business_date: businessDate,
    supplier_id: null,
    supplier_name: '',
    supplier_invoice_no: '',
    supplier_invoice_date: '',
    supplier_invoice_total: null,
    payment_type: 'CREDIT',
    extra_costs: [],
    lines: [],
    notes: '',
  };
}

export function newDraftToBackend(
  requestId: string,
  supplierId: number,
  businessDate: Ymd,
): BackendRequest<'grn_new_draft'> {
  return {
    client_request_id: draftCreateRequestId(requestId),
    supplier_id: supplierId,
    ...(businessDate !== '' ? { business_date: businessDate } : {}),
  };
}

/**
 * The label quantity is thousandths on the screens (as qty is), but the backend counts whole labels
 * (F13-FR-002, its default is the quantity rounded up). A line of no labels stays none.
 */
export function labelCountToBackend(labelQty: number): number {
  return labelQty <= 0 ? 0 : Math.ceil(labelQty / 1000);
}

/** The screens' label quantity (thousandths) for a backend count of labels. */
export function labelQtyFromBackend(count: number): number {
  return count * 1000;
}

function lineToBackend(l: GrnLine): BackendRequest<'grn_save_draft'>['lines'][number] {
  return {
    item_id: l.item_id,
    qty: l.qty,
    // Without `items.view_cost` the UI sends null for these: the backend keeps the stored values.
    ...(l.supplier_price !== null ? { supplier_price: l.supplier_price } : {}),
    ...(l.discount_bp !== null ? { discount_bp: l.discount_bp } : {}),
    margin_bp: l.margin_bp,
    selling_price: l.selling_price,
    update_price: l.update_price,
    label_qty: labelCountToBackend(l.label_qty),
  };
}

function extraToBackend(c: GrnExtraCost): BackendRequest<'grn_save_draft'>['extra_costs'][number] {
  return { description: c.description, amount: c.amount, payable_to: c.payable_to };
}

/** The save request for a draft whose backend id and supplier are known. */
export function saveRequestFromDraft(
  draft: GrnDraft,
  grnId: number,
  supplierId: number,
): BackendRequest<'grn_save_draft'> {
  return {
    grn_id: grnId,
    supplier_id: supplierId,
    ...(draft.business_date !== '' ? { business_date: draft.business_date } : {}),
    supplier_invoice_no: draft.supplier_invoice_no,
    ...(draft.supplier_invoice_date !== ''
      ? { supplier_invoice_date: draft.supplier_invoice_date }
      : {}),
    ...(draft.supplier_invoice_total !== null
      ? { supplier_invoice_total: draft.supplier_invoice_total }
      : {}),
    payment_type: draft.payment_type,
    notes: draft.notes,
    lines: draft.lines.map(lineToBackend),
    extra_costs: draft.extra_costs.map(extraToBackend),
  };
}

export function grnLineFromBackend(l: BGrnLine): GrnLine {
  return {
    line_no: l.line_no,
    item_id: l.item_id,
    item_code: l.item_code,
    description: l.item_description,
    unit: l.unit,
    qty: l.qty,
    supplier_price: l.supplier_price,
    discount_bp: l.discount_bp,
    // Cost fields are null without `items.view_cost` (SEC-009); the UI type is not nullable, so they
    // read as 0, as in the item cards.
    unit_cost: l.unit_cost ?? 0,
    landed_unit_cost: l.landed_unit_cost ?? 0,
    margin_bp: l.margin_bp,
    selling_price: l.selling_price,
    previous_selling_price: l.previous_selling_price ?? 0,
    update_price: l.update_price,
    value: l.value ?? 0,
    label_qty: labelQtyFromBackend(l.label_qty),
  };
}

/**
 * Totals with the same cost rule as the lines (null reads as 0). The backend has no quantity total
 * or line count, so both come from the lines.
 */
export function grnTotalsFromBackend(t: BGrnTotals, lines: GrnLine[]): GrnTotals {
  return {
    gross: t.gross ?? 0,
    discount_total: t.discount_total ?? 0,
    net_total: t.net_total ?? 0,
    extra_cost_total: t.extra_cost_total ?? 0,
    tax_total: t.tax_total ?? 0,
    grand_total: t.grand_total ?? 0,
    qty_total: lines.reduce((sum, l) => sum + l.qty, 0),
    item_count: lines.length,
  };
}

function extraFromBackend(c: BGrnExtra): GrnExtraCost {
  return { description: c.description, amount: c.amount, payable_to: c.payable_to };
}

/** A GRN as the UI reads it. Fields the backend detail does not carry are blank (noted in the type). */
export function grnFromBackend(d: BGrn): Grn {
  const lines = d.lines.map(grnLineFromBackend);
  return {
    id: d.id,
    number: d.number ?? '',
    status: d.status,
    business_date: d.business_date,
    supplier_id: d.supplier_id,
    supplier_name: d.supplier_name,
    supplier_invoice_no: d.supplier_invoice_no,
    supplier_invoice_date: d.supplier_invoice_date ?? '',
    supplier_invoice_total: d.supplier_invoice_total,
    payment_type: d.payment_type,
    extra_costs: d.extra_costs.map(extraFromBackend),
    lines,
    totals: grnTotalsFromBackend(d.totals, lines),
    notes: d.notes ?? '',
    posted_at: d.posted_at ?? '',
    // The backend GRN detail has no posted-by name or request id; the UI does not show either.
    posted_by: '',
    client_request_id: '',
  };
}

/** The UI draft of a backend GRN, with `draft_id` as the bridge names it (`grn-<id>` by default). */
export function grnDraftFromBackend(d: BGrn, draftId: string = `grn-${d.id}`): GrnDraft {
  return {
    draft_id: draftId,
    business_date: d.business_date,
    supplier_id: d.supplier_id,
    supplier_name: d.supplier_name,
    supplier_invoice_no: d.supplier_invoice_no,
    supplier_invoice_date: d.supplier_invoice_date ?? '',
    supplier_invoice_total: d.supplier_invoice_total,
    payment_type: d.payment_type,
    extra_costs: d.extra_costs.map(extraFromBackend),
    lines: d.lines.map(grnLineFromBackend),
    notes: d.notes ?? '',
  };
}

/** The validation result once the draft is saved: the saved lines, the backend totals and warnings. */
export function validateFromBackend(
  saved: BGrn,
  res: BackendResponse<'grn_validate'>,
): GrnValidateResult {
  const lines = saved.lines.map(grnLineFromBackend);
  return {
    lines,
    totals: grnTotalsFromBackend(res.totals, lines),
    warnings: res.warnings,
    errors: res.errors,
  };
}

/**
 * A draft with no supplier cannot be priced or saved (the backend needs a supplier for every GRN).
 * The UI shows the one error and zero totals; the lines are returned as entered.
 */
export function noSupplierValidation(draft: GrnDraft): GrnValidateResult {
  const error: FieldError = {
    field: 'supplier_id',
    code: 'REQUIRED',
    message: NO_SUPPLIER_MESSAGE,
  };
  const qty = draft.lines.reduce((sum, l) => sum + l.qty, 0);
  return {
    lines: draft.lines,
    totals: {
      gross: 0,
      discount_total: 0,
      net_total: 0,
      extra_cost_total: 0,
      tax_total: 0,
      grand_total: 0,
      qty_total: qty,
      item_count: draft.lines.length,
    },
    warnings: [],
    errors: [error],
  };
}

/** Shown when a save, post or validation needs a supplier the draft does not have yet. */
export const NO_SUPPLIER_MESSAGE = 'Choose a supplier before the GRN can be saved or posted.';

export function searchToBackend(req: GrnSearchRequest): BackendRequest<'grn_search'> {
  return {
    ...(req.query !== undefined ? { query: req.query } : {}),
    ...(req.supplier_id !== undefined ? { supplier_id: req.supplier_id } : {}),
    ...(req.status !== undefined ? { status: req.status } : {}),
    ...(req.from !== undefined ? { from: req.from } : {}),
    ...(req.to !== undefined ? { to: req.to } : {}),
    ...(req.limit !== undefined ? { limit: req.limit } : {}),
  };
}

/**
 * One row of the GRN register. A draft row carries its full UI draft (`draft`), so the list can
 * resume it; the summary alone has no payment type, invoice date or posting time, so those stay out.
 */
export function listRowFromBackend(row: BSummary, draft?: GrnDraft): GrnListRow {
  return {
    id: row.id,
    draft_id: draft ? draft.draft_id : null,
    number: row.number ?? '',
    status: row.status,
    business_date: row.business_date,
    supplier_id: row.supplier_id,
    supplier_name: row.supplier_name,
    supplier_invoice_no: row.supplier_invoice_no,
    grand_total: row.grand_total,
    item_count: row.line_count,
    posted_at: null,
    posted_by: null,
    ...(draft ? { draft } : {}),
  };
}

/**
 * The printed GRN as the UI shows it: the backend's plain text split into lines. The backend renders
 * one (dot-matrix) template, so `kind` is recorded but does not change the text.
 */
export function printPreviewFromBackend(
  doc: BackendResponse<'grn_print'>,
  grnId: number,
  number: string,
  kind: PrintKind,
): PrintPreviewResult {
  const lines = doc.content.replace(/\r?\n$/, '').split('\n');
  return {
    doc_type: 'GRN',
    doc_id: grnId,
    doc_no: number,
    kind,
    columns: lines.reduce((widest, l) => Math.max(widest, l.length), 0),
    title: 'Goods received note',
    copy_label: doc.copy_no > 1 ? `Copy ${doc.copy_no}` : null,
    lines,
    prototype: false,
  };
}

export function savedDraftFromBackend(
  saved: BGrn,
  owner: { id: number; full_name: string },
  draftId: string,
  updatedAt: string,
): SavedGrnDraft {
  return {
    draft_id: draftId,
    owner_user_id: owner.id,
    owner_name: owner.full_name,
    updated_at: updatedAt,
    draft: grnDraftFromBackend(saved, draftId),
  };
}
