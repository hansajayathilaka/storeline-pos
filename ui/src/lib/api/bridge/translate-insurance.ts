// Pure translations for F09 insurance claim bills. A bill is a claim document: the backend keeps the
// header and lines, numbers the bill on issue and answers the totals; nothing here prices a line.
// Line shapes are the quotation line shapes (the same DocLine), so the quotation translators are reused.
// The header sends only the fields the user filled in; the backend replaces the whole header on update.
import type { BackendRequest, BackendResponse } from './backend';
import type {
  InsuranceBill,
  InsuranceBillCreateRequest,
  InsuranceBillHeader,
  InsuranceBillSearchRequest,
  InsuranceBillSummary,
  InsuranceBillUpdateRequest,
  InsurancePrintResult,
} from '../contract/insurance';
import * as quotations from './translate-quotations';

type BBill = BackendResponse<'insurance_bill_get'>;
type BSummary = BackendResponse<'insurance_bill_search'>['rows'][number];
type BHeaderIn = BackendRequest<'insurance_bill_create'>['header'];

/** A text field as the backend takes it: trimmed, and absent when blank. */
function text(key: keyof BHeaderIn, value: string): Partial<BHeaderIn> {
  const v = value.trim();
  return v === '' ? {} : { [key]: v };
}

/**
 * The header the backend takes. A chosen customer supplies the claimant (name, address and phone are
 * copied by the backend), so the typed claimant fields are sent only when there is no customer.
 */
export function headerToBackend(h: InsuranceBillHeader): BHeaderIn {
  const claimant =
    h.customer_id === null
      ? {
          ...text('claimant_name', h.claimant_name),
          ...text('claimant_address', h.claimant_address),
          ...text('claimant_phone', h.claimant_phone),
        }
      : {};
  return {
    business_date: h.business_date,
    ...(h.customer_id !== null ? { customer_id: h.customer_id } : {}),
    ...claimant,
    ...text('insurer_name', h.insurer_name),
    ...text('policy_no', h.policy_no),
    ...text('claim_no', h.claim_no),
    ...text('vehicle_no', h.vehicle_no),
    ...text('vehicle_model', h.vehicle_model),
    ...text('notes', h.notes),
  };
}

export function createToBackend(
  req: InsuranceBillCreateRequest,
): BackendRequest<'insurance_bill_create'> {
  return {
    client_request_id: req.client_request_id,
    header: headerToBackend(req.header),
    lines: req.lines.map(quotations.lineToBackend),
  };
}

export function updateToBackend(
  req: InsuranceBillUpdateRequest,
): BackendRequest<'insurance_bill_update'> {
  return {
    bill_id: req.bill_id,
    header: headerToBackend(req.header),
    lines: req.lines.map(quotations.lineToBackend),
  };
}

/** A bill as the screen reads it: the header fields as stored, the lines, the totals and the actions allowed. */
export function billFromBackend(d: BBill): InsuranceBill {
  return {
    id: d.id,
    number: d.number ?? null,
    revision: d.revision,
    status: d.status,
    business_date: d.business_date,
    customer_id: d.customer_id ?? null,
    claimant_name: d.claimant_name,
    claimant_address: d.claimant_address,
    claimant_phone: d.claimant_phone,
    insurer_name: d.insurer_name,
    policy_no: d.policy_no,
    claim_no: d.claim_no,
    vehicle_no: d.vehicle_no,
    vehicle_model: d.vehicle_model,
    salesperson_user_id: d.salesperson_user_id,
    salesperson_name: d.salesperson_name,
    gross: d.gross,
    discount: d.discount,
    net_total: d.net_total,
    notes: d.notes,
    superseded_by: d.superseded_by ?? null,
    cancel_reason: d.cancel_reason ?? null,
    invoice_ids: d.invoice_ids,
    printed_count: d.printed_count,
    lines: d.lines.map(quotations.lineFromBackend),
    editable: d.editable,
    can_revise: d.can_revise,
    can_cancel: d.can_cancel,
    row_version: d.row_version,
  };
}

/** The header of a bill as the screen edits it, from a stored bill. */
export function headerFromBill(b: InsuranceBill): InsuranceBillHeader {
  return {
    business_date: b.business_date,
    customer_id: b.customer_id,
    claimant_name: b.claimant_name,
    claimant_address: b.claimant_address,
    claimant_phone: b.claimant_phone,
    insurer_name: b.insurer_name,
    policy_no: b.policy_no,
    claim_no: b.claim_no,
    vehicle_no: b.vehicle_no,
    vehicle_model: b.vehicle_model,
    notes: b.notes,
  };
}

export function summaryFromBackend(r: BSummary): InsuranceBillSummary {
  return {
    id: r.id,
    number: r.number ?? null,
    revision: r.revision,
    status: r.status,
    business_date: r.business_date,
    claimant_name: r.claimant_name,
    insurer_name: r.insurer_name,
    claim_no: r.claim_no,
    salesperson_user_id: r.salesperson_user_id,
    net_total: r.net_total,
  };
}

export function searchToBackend(
  req: InsuranceBillSearchRequest,
): BackendRequest<'insurance_bill_search'> {
  const query = req.query?.trim() ?? '';
  const insurer = req.insurer_name?.trim() ?? '';
  return {
    ...(query !== '' ? { query } : {}),
    ...(insurer !== '' ? { insurer_name: insurer } : {}),
    ...(req.customer_id !== undefined ? { customer_id: req.customer_id } : {}),
    ...(req.status !== undefined ? { status: req.status } : {}),
    ...(req.from ? { from: req.from } : {}),
    ...(req.to ? { to: req.to } : {}),
    ...(req.limit !== undefined ? { limit: req.limit } : {}),
  };
}

export function printFromBackend(
  res: BackendResponse<'insurance_bill_print'>,
): InsurancePrintResult {
  return { content: res.content, copy_no: res.copy_no };
}
