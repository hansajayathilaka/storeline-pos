import type {
  FieldError,
  InvoiceDraft,
  InvoiceLine,
  Quotation,
  QuotationDraft,
  QuotationLine,
  QuotationValidateResult,
} from '../../types';
import { addDays } from '../../../format/date';
import { divRoundHalfUp, lineAmounts, normaliseLine } from '../rules/invoice';
import { writeAudit } from './audit';
import { fail, requirePermission, type Ctx, type HandlerTable } from './context';

const PERMISSION = 'sales.quotation.*';

let seq = 0;
function newDraftId(): string {
  seq += 1;
  return `quote-${Date.now().toString(36)}-${seq}`;
}

function validDays(ctx: Ctx): number {
  const setting = ctx.db.settings.find((s) => s.key === 'quotations.valid_days');
  return typeof setting?.value === 'number' && setting.value > 0 ? setting.value : 14;
}

function normaliseLines(lines: QuotationLine[]): QuotationLine[] {
  return lines.map((line, i) => ({ ...normaliseLine({ ...line, line_no: i + 1 }) }));
}

function totalsOf(lines: QuotationLine[]): {
  gross: number;
  discount: number;
  net_total: number;
} {
  const gross = lines.reduce((a, l) => a + lineAmounts(l).gross, 0);
  const discount = lines.reduce((a, l) => a + divRoundHalfUp(l.qty * l.discount_amount, 1000), 0);
  const net_total = lines.reduce((a, l) => a + l.amount, 0);
  return { gross, discount, net_total };
}

function errorsOf(lines: QuotationLine[]): FieldError[] {
  const errors: FieldError[] = [];
  for (const line of lines) {
    if (line.qty === 0) {
      errors.push({
        field: 'qty',
        line_no: line.line_no,
        code: 'QTY_ZERO',
        message: 'Quantity cannot be zero.',
      });
    }
  }
  return errors;
}

function allocateNumber(ctx: Ctx, kind: Quotation['kind']): string {
  const docType = kind === 'PROFORMA' ? 'PROFORMA' : 'QUOTATION';
  const series = ctx.db.number_series.find((s) => s.doc_type === docType);
  if (!series) fail('CONFLICT', 'The quotation number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date(ctx.now()).toISOString();
  return number;
}

function clone(q: Quotation): Quotation {
  return structuredClone(q);
}

export const quotationHandlers: HandlerTable = {
  quotation_new_draft(ctx, _req) {
    requirePermission(ctx, PERMISSION);
    const draft: QuotationDraft = {
      kind: 'QUOTE',
      business_date: ctx.db.anchor_date,
      valid_until: addDays(ctx.db.anchor_date, validDays(ctx)),
      customer_id: null,
      customer_name: 'Walk-in',
      customer_phone: '',
      mechanic_id: null,
      lines: [],
      notes: '',
    };
    return structuredClone(draft);
  },

  quotation_validate(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const lines = normaliseLines(req.draft.lines);
    const result: QuotationValidateResult = {
      lines,
      totals: totalsOf(lines),
      errors: errorsOf(lines),
    };
    return structuredClone(result);
  },

  quotation_save(ctx, req) {
    const user = requirePermission(ctx, PERMISSION);
    const draft = req.draft;
    const lines = normaliseLines(draft.lines);
    const errors = errorsOf(lines);
    if (errors.length > 0) {
      fail('VALIDATION', errors[0]?.message ?? 'The quotation is not valid.', { errors });
    }
    const totals = totalsOf(lines);
    const existing =
      req.quotation_id === undefined
        ? undefined
        : ctx.db.quotations.find((q) => q.id === req.quotation_id);
    if (req.quotation_id !== undefined && !existing) {
      fail('NOT_FOUND', 'That quotation no longer exists.');
    }
    if (existing) {
      existing.kind = draft.kind;
      existing.valid_until = draft.valid_until;
      existing.customer_id = draft.customer_id;
      existing.customer_name = draft.customer_name;
      existing.customer_phone = draft.customer_phone;
      existing.mechanic_id = draft.mechanic_id;
      existing.lines = lines;
      existing.notes = draft.notes.trim();
      existing.gross = totals.gross;
      existing.discount = totals.discount;
      existing.net_total = totals.net_total;
      existing.salesperson_user_id = user.id;
      existing.salesperson_name = user.full_name;
      writeAudit(ctx, 'UPDATE', 'quotation', existing.number);
      return clone(existing);
    }
    const id = Math.max(0, ...ctx.db.quotations.map((q) => q.id)) + 1;
    const quotation: Quotation = {
      id,
      number: allocateNumber(ctx, draft.kind),
      kind: draft.kind,
      revision: 1,
      business_date: draft.business_date,
      valid_until: draft.valid_until,
      status: 'DRAFT',
      customer_id: draft.customer_id,
      customer_name: draft.customer_name,
      customer_phone: draft.customer_phone,
      salesperson_user_id: user.id,
      salesperson_name: user.full_name,
      mechanic_id: draft.mechanic_id,
      lines,
      gross: totals.gross,
      discount: totals.discount,
      net_total: totals.net_total,
      notes: draft.notes.trim(),
      converted_invoice_id: null,
      created_at: new Date(ctx.now()).toISOString(),
    };
    ctx.db.quotations.push(quotation);
    writeAudit(ctx, 'CREATE', 'quotation', quotation.number);
    return clone(quotation);
  },

  quotation_list(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const q = (req.query ?? '').trim().toUpperCase();
    const rows = ctx.db.quotations.filter((row) => {
      if (req.status !== undefined && row.status !== req.status) return false;
      if (req.from !== undefined && row.business_date < req.from) return false;
      if (req.to !== undefined && row.business_date > req.to) return false;
      if (req.customer_id !== undefined && row.customer_id !== req.customer_id) return false;
      if (req.min_amount !== undefined && row.net_total < req.min_amount) return false;
      if (req.max_amount !== undefined && row.net_total > req.max_amount) return false;
      if (q !== '' && !`${row.number} ${row.customer_name}`.toUpperCase().includes(q)) return false;
      return true;
    });
    return rows
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id)
      .slice(0, Math.max(1, Math.min(req.limit ?? 100, 200)))
      .map(clone);
  },

  quotation_get(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const row =
      req.id !== undefined
        ? ctx.db.quotations.find((q) => q.id === req.id)
        : ctx.db.quotations.find((q) => q.number === req.number);
    if (!row) fail('NOT_FOUND', 'That quotation no longer exists.');
    return clone(row);
  },

  quotation_convert_to_invoice(ctx, req) {
    const user = requirePermission(ctx, PERMISSION);
    const quotation = ctx.db.quotations.find((q) => q.id === req.id);
    if (!quotation) fail('NOT_FOUND', 'That quotation no longer exists.');
    if (quotation.status === 'CONVERTED') {
      fail('CONFLICT', 'This quotation has already been converted.');
    }
    if (quotation.status === 'CANCELLED') {
      fail('VALIDATION', 'A cancelled quotation cannot be converted.');
    }
    const expired = quotation.valid_until < ctx.db.anchor_date;
    const byId = new Map(ctx.db.items.map((i) => [i.id, i]));
    const lines: InvoiceLine[] = quotation.lines
      .filter((l) => byId.has(l.item_id))
      .map((l, i) => {
        const item = byId.get(l.item_id);
        const price = expired && item ? item.selling_price : l.unit_price;
        return {
          ...l,
          line_no: i + 1,
          unit_price: price,
          discount_amount: expired ? 0 : l.discount_amount,
          discount_bp: expired ? 0 : l.discount_bp,
          net_unit_price: price,
          amount: divRoundHalfUp(l.qty * price, 1000),
        };
      });
    if (lines.length === 0) {
      fail('VALIDATION', 'This quotation has no convertible item lines.');
    }
    const draft: InvoiceDraft = {
      draft_id: newDraftId(),
      business_date: ctx.db.anchor_date,
      customer_id: quotation.customer_id,
      customer_name: quotation.customer_name,
      customer_phone: quotation.customer_phone,
      salesperson_user_id: user.id,
      mechanic_id: quotation.mechanic_id,
      vehicle_no: '',
      invoice_discount_bp: 0,
      invoice_discount_amount: 0,
      lines,
      tenders: [],
      notes: `From quotation ${quotation.number}`,
    };
    // A saved DRAFT is issued by the conversion, as the bridge does against the backend.
    quotation.status = 'CONVERTED';
    writeAudit(ctx, 'CONVERT', 'quotation', `${quotation.number} → invoice draft`);
    return { quotation: clone(quotation), draft: structuredClone(draft) };
  },
};
