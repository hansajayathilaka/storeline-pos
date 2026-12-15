import type {
  FieldError,
  Grn,
  GrnDraft,
  GrnLine,
  GrnListRow,
  GrnTotals,
  Item,
  SavedGrnDraft,
  Warning,
} from '../../types';
import { addDays } from '../../../format/date';
import { nextId, syncSupplier } from '../rules/ap';
import {
  applyExtraCosts,
  computeGrnTotals,
  normaliseGrnLine,
  sellingFromMargin,
  unitCostOf,
} from '../rules/grn';
import { renderGrnPreview } from '../rules/print';
import { marginBpOf } from '../rules/rounding';
import { writeAudit } from './audit';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';
import type { DbState, StoredUser } from '../db';

let draftSeq = 0;
function newDraftId(): string {
  draftSeq += 1;
  return `grn-${Date.now().toString(36)}-${draftSeq}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

function itemMap(db: DbState): Map<number, Item> {
  return new Map(db.items.map((i) => [i.id, i]));
}

interface Prepared {
  lines: GrnLine[];
  totals: GrnTotals;
  warnings: Warning[];
  errors: FieldError[];
}

function prepare(ctx: Ctx, draft: GrnDraft): Prepared {
  const items = itemMap(ctx.db);
  const errors: FieldError[] = [];
  const warnings: Warning[] = [];

  if (draft.supplier_id === null) {
    errors.push({
      field: 'supplier_id',
      code: 'SUPPLIER_REQUIRED',
      message: 'Choose the supplier.',
    });
  } else if (!ctx.db.suppliers.some((s) => s.id === draft.supplier_id)) {
    errors.push({
      field: 'supplier_id',
      code: 'SUPPLIER_NOT_FOUND',
      message: 'That supplier no longer exists.',
    });
  }
  if (draft.supplier_invoice_no.trim() === '') {
    errors.push({
      field: 'supplier_invoice_no',
      code: 'INVOICE_NO_REQUIRED',
      message: 'Enter the supplier invoice number.',
    });
  }
  if (draft.lines.length === 0) {
    errors.push({ field: 'lines', code: 'LINES_REQUIRED', message: 'Add at least one line.' });
  }

  const normalised: GrnLine[] = [];
  for (const raw of draft.lines) {
    const item = items.get(raw.item_id);
    if (!item) {
      errors.push({
        field: 'item_id',
        line_no: raw.line_no,
        code: 'ITEM_NOT_FOUND',
        message: 'That item no longer exists.',
      });
      continue;
    }
    if (raw.qty <= 0) {
      errors.push({
        field: 'qty',
        line_no: raw.line_no,
        code: 'QTY_ZERO',
        message: 'Quantity must be more than zero.',
      });
    }
    normalised.push(normaliseGrnLine(raw, item));
  }
  const lines = applyExtraCosts(normalised, draft.extra_costs);
  const totals = computeGrnTotals(lines, draft.extra_costs);

  const invoiceNo = draft.supplier_invoice_no.trim().toUpperCase();
  if (invoiceNo !== '' && draft.supplier_id !== null) {
    const duplicate = ctx.db.grns.some(
      (g) =>
        g.status === 'POSTED' &&
        g.supplier_id === draft.supplier_id &&
        g.supplier_invoice_no.trim().toUpperCase() === invoiceNo,
    );
    if (duplicate) {
      warnings.push({
        code: 'GRN_DUPLICATE_SUPPLIER_INVOICE',
        key: `GRN_DUPLICATE:${invoiceNo}`,
        message: `Supplier invoice ${draft.supplier_invoice_no} was already received.`,
        details: { invoice_no: draft.supplier_invoice_no },
      });
    }
  }
  if (draft.supplier_invoice_total !== null && draft.supplier_invoice_total > 0) {
    const difference = totals.grand_total - draft.supplier_invoice_total;
    if (Math.abs(difference) > 100) {
      warnings.push({
        code: 'GRN_TOTAL_MISMATCH',
        key: `GRN_TOTAL:${difference}`,
        message: 'The GRN total differs from the supplier invoice.',
        details: {
          grn_total: totals.grand_total,
          supplier_total: draft.supplier_invoice_total,
          difference,
        },
      });
    }
  }

  return { lines, totals, warnings, errors };
}

function allocateNumber(db: DbState): string {
  const series = db.number_series.find((s) => s.doc_type === 'GRN');
  if (!series) fail('CONFLICT', 'The GRN number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date().toISOString();
  return number;
}

function saveDraftRow(ctx: Ctx, user: StoredUser, draft: GrnDraft, now: number): SavedGrnDraft {
  const updated_at = new Date(now).toISOString();
  const existing = ctx.db.grn_drafts.find((d) => d.draft_id === draft.draft_id);
  if (existing) {
    existing.draft = structuredClone(draft);
    existing.updated_at = updated_at;
  } else {
    ctx.db.grn_drafts.push({
      draft_id: draft.draft_id,
      user_id: user.id,
      updated_at,
      draft: structuredClone(draft),
    });
  }
  return {
    draft_id: draft.draft_id,
    owner_user_id: user.id,
    owner_name: user.full_name,
    updated_at,
    draft: structuredClone(draft),
  };
}

function draftTotals(draft: GrnDraft): GrnTotals {
  const lines = applyExtraCosts(draft.lines, draft.extra_costs);
  return computeGrnTotals(lines, draft.extra_costs);
}

function rowMatches(
  row: GrnListRow,
  req: { query?: string; supplier_id?: number; from?: string; to?: string; status?: string },
): boolean {
  if (req.supplier_id !== undefined && row.supplier_id !== req.supplier_id) return false;
  if (req.from !== undefined && row.business_date < req.from) return false;
  if (req.to !== undefined && row.business_date > req.to) return false;
  if (req.status !== undefined && row.status !== req.status) return false;
  const q = (req.query ?? '').trim().toUpperCase();
  if (q === '') return true;
  return (
    row.number.toUpperCase().includes(q) ||
    row.supplier_name.toUpperCase().includes(q) ||
    row.supplier_invoice_no.toUpperCase().includes(q)
  );
}

export const grnHandlers: HandlerTable = {
  grn_new_draft(ctx, _req) {
    requirePermission(ctx, 'stock.receive');
    const draft: GrnDraft = {
      draft_id: newDraftId(),
      business_date: ctx.db.anchor_date,
      supplier_id: null,
      supplier_name: '',
      supplier_invoice_no: '',
      supplier_invoice_date: ctx.db.anchor_date,
      supplier_invoice_total: null,
      payment_type: 'CREDIT',
      extra_costs: [],
      lines: [],
      notes: '',
    };
    return draft;
  },

  grn_save_draft(ctx, req) {
    const user = requirePermission(ctx, 'stock.receive');
    const draft = structuredClone(req.draft);
    if (!draft.draft_id) draft.draft_id = newDraftId();
    return saveDraftRow(ctx, user, draft, ctx.now());
  },

  grn_calculate_line(ctx, req) {
    requirePermission(ctx, 'stock.receive');
    const item =
      req.item_id !== undefined ? ctx.db.items.find((i) => i.id === req.item_id) : undefined;
    const unit_cost = unitCostOf(req.supplier_price, req.discount_bp);
    const current = item?.selling_price ?? 0;
    const selling_price = sellingFromMargin(unit_cost, req.margin_bp, current);
    return {
      unit_cost,
      selling_price,
      margin_bp: unit_cost > 0 ? marginBpOf(unit_cost, selling_price) : 0,
    };
  },

  grn_validate(ctx, req) {
    requirePermission(ctx, 'stock.receive');
    const prepared = prepare(ctx, req.draft);
    return structuredClone({
      lines: prepared.lines,
      totals: prepared.totals,
      warnings: prepared.warnings,
      errors: prepared.errors,
    });
  },

  grn_post(ctx, req) {
    const user = requirePermission(ctx, 'stock.receive');
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');

    const existing = ctx.db.grns.find((g) => g.client_request_id === clientRequestId);
    if (existing) return structuredClone(existing);

    const draft = structuredClone(req.draft);
    const prepared = prepare(ctx, draft);
    if (prepared.errors.length > 0) {
      fail('VALIDATION', prepared.errors[0]?.message ?? 'The GRN is not valid.', {
        errors: prepared.errors,
      });
    }
    const ack = new Set(req.acknowledged_warnings);
    const unacked = prepared.warnings.filter((w) => !ack.has(w.key));
    if (unacked.length > 0) {
      fail('VALIDATION', 'Acknowledge the warnings before posting.', { warnings: unacked });
    }

    const number = allocateNumber(ctx.db);
    const id = nextId(ctx.db.grns);
    const items = itemMap(ctx.db);
    const nowIso = new Date(ctx.now()).toISOString();

    for (const line of prepared.lines) {
      const item = items.get(line.item_id);
      if (!item?.is_stock) continue;
      ctx.db.stock_movements.push({
        id: nextId(ctx.db.stock_movements),
        item_id: line.item_id,
        business_date: draft.business_date,
        type: 'GRN',
        qty: line.qty,
        unit_cost: line.landed_unit_cost,
        source_type: 'GRN',
        source_no: number,
        party_name: draft.supplier_name,
        user_code: user.code,
      });
      const oldCost = item.last_cost;
      const oldPrice = item.selling_price;
      if (line.landed_unit_cost !== oldCost) {
        ctx.db.price_history.push({
          id: nextId(ctx.db.price_history),
          item_id: item.id,
          changed_at: nowIso,
          changed_by: user.code,
          field: 'last_cost',
          old_value: oldCost,
          new_value: line.landed_unit_cost,
          source: `GRN ${number}`,
        });
        item.last_cost = line.landed_unit_cost;
      }
      if (line.update_price && line.selling_price !== oldPrice) {
        ctx.db.price_history.push({
          id: nextId(ctx.db.price_history),
          item_id: item.id,
          changed_at: nowIso,
          changed_by: user.code,
          field: 'selling_price',
          old_value: oldPrice,
          new_value: line.selling_price,
          source: `GRN ${number}`,
        });
        item.selling_price = line.selling_price;
      }
      item.margin_bp = marginBpOf(item.last_cost, item.selling_price);
      item.last_supplier_discount_bp = line.discount_bp ?? 0;
    }

    const supplier = ctx.db.suppliers.find((s) => s.id === draft.supplier_id);
    if (draft.payment_type === 'CREDIT' && supplier) {
      const docDate = draft.supplier_invoice_date || draft.business_date;
      const dueDate = addDays(docDate, supplier.terms_days || 30);
      ctx.db.ap_open_items.push({
        id: nextId(ctx.db.ap_open_items),
        supplier_id: supplier.id,
        doc_type: 'GRN',
        doc_id: id,
        doc_no: number,
        supplier_invoice_no: draft.supplier_invoice_no.trim(),
        doc_date: docDate,
        due_date: dueDate,
        original_amount: prepared.totals.grand_total,
        open_amount: prepared.totals.grand_total,
        status: 'OPEN',
        overdue_days: 0,
      });
      ctx.db.ap_entries.push({
        id: nextId(ctx.db.ap_entries),
        supplier_id: supplier.id,
        business_date: draft.business_date,
        doc_type: 'GRN',
        doc_id: id,
        doc_no: number,
        description: `GRN ${number}`,
        debit: 0,
        credit: prepared.totals.grand_total,
        running_balance: 0,
      });
      syncSupplier(ctx.db, supplier.id, ctx.db.anchor_date);
    }

    const grn: Grn = {
      id,
      number,
      status: 'POSTED',
      business_date: draft.business_date,
      supplier_id: draft.supplier_id ?? 0,
      supplier_name: draft.supplier_name,
      supplier_invoice_no: draft.supplier_invoice_no.trim(),
      supplier_invoice_date: draft.supplier_invoice_date,
      supplier_invoice_total: draft.supplier_invoice_total,
      payment_type: draft.payment_type,
      extra_costs: draft.extra_costs.map((e) => ({ ...e })),
      lines: prepared.lines,
      totals: prepared.totals,
      notes: draft.notes,
      posted_at: nowIso,
      posted_by: user.code,
      client_request_id: clientRequestId,
    };
    ctx.db.grns.push(grn);
    ctx.db.grn_drafts = ctx.db.grn_drafts.filter((d) => d.draft_id !== draft.draft_id);
    writeAudit(ctx, 'POST', 'grn', `${grn.number} from ${grn.supplier_name}`);
    return structuredClone(grn);
  },

  grn_get(ctx, req) {
    requireSession(ctx);
    const grn =
      req.id !== undefined
        ? ctx.db.grns.find((g) => g.id === req.id)
        : ctx.db.grns.find((g) => g.number === req.number);
    if (!grn) fail('NOT_FOUND', 'That GRN no longer exists.');
    return structuredClone(grn);
  },

  grn_search(ctx, req) {
    const user = requirePermission(ctx, 'stock.receive');
    const seeAll = user.role_code === 'MANAGER' || user.role_code === 'OWNER';
    const posted: GrnListRow[] = ctx.db.grns.map((g) => ({
      id: g.id,
      draft_id: null,
      number: g.number,
      status: 'POSTED',
      business_date: g.business_date,
      supplier_id: g.supplier_id,
      supplier_name: g.supplier_name,
      supplier_invoice_no: g.supplier_invoice_no,
      supplier_invoice_date: g.supplier_invoice_date,
      payment_type: g.payment_type,
      grand_total: g.totals.grand_total,
      item_count: g.lines.length,
      posted_at: g.posted_at,
      posted_by: g.posted_by,
    }));
    const drafts: GrnListRow[] = ctx.db.grn_drafts
      .filter((d) => seeAll || d.user_id === user.id)
      .map((d) => ({
        id: null,
        draft_id: d.draft_id,
        number: 'DRAFT',
        status: 'DRAFT',
        business_date: d.draft.business_date,
        supplier_id: d.draft.supplier_id,
        supplier_name: d.draft.supplier_name,
        supplier_invoice_no: d.draft.supplier_invoice_no,
        supplier_invoice_date: d.draft.supplier_invoice_date,
        payment_type: d.draft.payment_type,
        grand_total: draftTotals(d.draft).grand_total,
        item_count: d.draft.lines.length,
        posted_at: null,
        posted_by: null,
        draft: structuredClone(d.draft),
      }));
    return [...posted, ...drafts]
      .filter((r) => rowMatches(r, req))
      .sort(
        (a, b) =>
          b.business_date.localeCompare(a.business_date) || b.number.localeCompare(a.number),
      )
      .slice(0, Math.max(1, Math.min(req.limit ?? 100, 200)));
  },

  grn_print(ctx, req) {
    requireSession(ctx);
    const grn = ctx.db.grns.find((g) => g.id === req.grn_id);
    if (!grn) fail('NOT_FOUND', 'That GRN no longer exists.');
    return renderGrnPreview(grn, ctx.db.company, req.kind ?? 'DOT_MATRIX');
  },
};
