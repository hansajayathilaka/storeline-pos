import type {
  FieldError,
  InvoiceDraft,
  InvoiceLine,
  InvoiceTotals,
  InvoiceValidateResult,
  Item,
  PrintKind,
  PrintPreviewResult,
  SalesInvoice,
  SavedDraft,
  Warning,
} from '../../types';
import { onHandMap, type DbState, type StoredUser } from '../db';
import { computeTotals, divRoundHalfUp, normaliseLine } from '../rules/invoice';
import { renderInvoicePreview } from '../rules/print';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

let draftSeq = 0;
function newDraftId(): string {
  draftSeq += 1;
  return `draft-${Date.now().toString(36)}-${draftSeq}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

function canSeeCost(ctx: Ctx): boolean {
  return ctx.permissions.includes('items.view_cost');
}

function cloneInvoice(inv: SalesInvoice, cost: boolean): SalesInvoice {
  const out = structuredClone(inv);
  if (cost) return out;
  out.lines = out.lines.map((l) => ({ ...l, cost_amount: undefined }));
  delete out.totals.cost_total;
  delete out.totals.profit;
  delete out.totals.margin_bp;
  return out;
}

function itemMap(db: DbState): Map<number, Item> {
  return new Map(db.items.map((i) => [i.id, i]));
}

function withCosts(draft: InvoiceDraft, items: Map<number, Item>): InvoiceLine[] {
  return draft.lines.map((line, i) => {
    const item = items.get(line.item_id);
    const normalised = normaliseLine({ ...line, line_no: line.line_no || i + 1 });
    const cost_amount = item?.is_stock ? divRoundHalfUp(normalised.qty * item.last_cost, 1000) : 0;
    return { ...normalised, cost_amount };
  });
}

interface Prepared {
  lines: InvoiceLine[];
  totals: InvoiceTotals;
  warnings: Warning[];
  errors: FieldError[];
  belowFloor: { line_no: number; item: Item; price: number; floor: number }[];
}

function prepare(ctx: Ctx, draft: InvoiceDraft): Prepared {
  const items = itemMap(ctx.db);
  const lines = withCosts(draft, items);
  const errors: FieldError[] = [];
  const warnings: Warning[] = [];

  for (const line of lines) {
    if (!items.has(line.item_id)) {
      errors.push({
        field: 'item_id',
        line_no: line.line_no,
        code: 'ITEM_NOT_FOUND',
        message: 'That item no longer exists.',
      });
    }
    if (line.qty === 0) {
      errors.push({
        field: 'qty',
        line_no: line.line_no,
        code: 'QTY_ZERO',
        message: 'Quantity cannot be zero.',
      });
    }
  }

  const totals = computeTotals(lines, draft, canSeeCost(ctx));
  const onHand = onHandMap(ctx.db);
  const sold = new Map<number, number>();
  for (const line of lines) sold.set(line.item_id, (sold.get(line.item_id) ?? 0) + line.qty);
  for (const [itemId, qty] of sold) {
    const item = items.get(itemId);
    if (!item?.is_stock) continue;
    const have = onHand.get(itemId) ?? 0;
    if (have - qty < 0) {
      warnings.push({
        code: 'STOCK_NEGATIVE_WARNING',
        key: `STOCK_NEGATIVE:${itemId}`,
        message: `On hand ${have / 1000} for ${item.code}, short by ${(qty - have) / 1000}.`,
        details: { item: item.code, on_hand: have, qty, shortfall: qty - have },
      });
    }
  }

  if (totals.on_account > 0) {
    if (draft.customer_id === null) {
      errors.push({
        field: 'customer_id',
        code: 'ACCOUNT_REQUIRED',
        message: 'Select an account customer for the balance',
      });
    } else {
      const customer = ctx.db.customers.find((c) => c.id === draft.customer_id);
      if (customer) {
        if (customer.on_hold) {
          warnings.push({
            code: 'CUSTOMER_ON_HOLD_WARNING',
            key: `CUSTOMER_ON_HOLD:${customer.id}`,
            message: `${customer.name} is on hold.`,
            details: { customer: customer.name },
          });
        }
        if (customer.overdue > 0) {
          warnings.push({
            code: 'CREDIT_OVERDUE_WARNING',
            key: `CREDIT_OVERDUE:${customer.id}`,
            message: `${customer.name} has overdue items.`,
            details: { customer: customer.name, overdue: customer.overdue },
          });
        }
        if (
          customer.credit_limit > 0 &&
          customer.balance + totals.on_account > customer.credit_limit
        ) {
          warnings.push({
            code: 'CREDIT_LIMIT_WARNING',
            key: `CREDIT_LIMIT:${customer.id}`,
            message: `${customer.name} would exceed the credit limit.`,
            details: {
              customer: customer.name,
              limit: customer.credit_limit,
              balance: customer.balance,
              new_amount: totals.on_account,
            },
          });
        }
      }
    }
  }

  const belowFloor: Prepared['belowFloor'] = [];
  if (!ctx.permissions.includes('sales.invoice.price_below_cost')) {
    for (const line of lines) {
      const item = items.get(line.item_id);
      if (!item?.is_stock) continue;
      if (line.net_unit_price < item.last_cost && (line.unit_price > 0 || line.amount !== 0)) {
        belowFloor.push({
          line_no: line.line_no,
          item,
          price: line.net_unit_price,
          floor: item.last_cost,
        });
      }
    }
  }

  return { lines, totals, warnings, errors, belowFloor };
}

function approvalTokenOf(draft: InvoiceDraft, explicit?: string): string | null {
  return explicit ?? draft.lines.find((l) => l.approval_token)?.approval_token ?? null;
}

function approvalFor(ctx: Ctx, token: string | null): { approver_name: string } | null {
  if (!token) return null;
  const record = ctx.db.approvals.find((a) => a.token === token && !a.used);
  if (!record) return null;
  if (record.expires_at <= new Date(ctx.now()).toISOString()) return null;
  const approver = ctx.db.users.find((u) => u.id === record.approver_id);
  return { approver_name: approver?.full_name ?? 'Supervisor' };
}

function requireFloorApproval(ctx: Ctx, draft: InvoiceDraft, prepared: Prepared): void {
  if (prepared.belowFloor.length === 0) return;
  const token = approvalTokenOf(draft);
  if (approvalFor(ctx, token)) return;
  const first = prepared.belowFloor[0];
  if (!first) return;
  fail('APPROVAL_REQUIRED', 'Price below cost. A supervisor must approve this line.', {
    action: 'sales.invoice.price_below_cost',
    line_no: first.line_no,
    item: first.item.code,
    price: first.price,
    floor: first.floor,
  });
}

function allocateNumber(db: DbState): string {
  const series = db.number_series.find((s) => s.doc_type === 'INVOICE');
  if (!series) fail('CONFLICT', 'The invoice number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date().toISOString();
  return number;
}

function saveDraftRow(ctx: Ctx, user: StoredUser, draft: InvoiceDraft, now: number): SavedDraft {
  const updated_at = new Date(now).toISOString();
  const existing = ctx.db.sales_drafts.find((d) => d.draft_id === draft.draft_id);
  if (existing) {
    existing.draft = structuredClone(draft);
    existing.updated_at = updated_at;
  } else {
    ctx.db.sales_drafts.push({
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

function renderPrint(
  ctx: Ctx,
  invoice: SalesInvoice,
  kind: PrintKind,
  copyLabel: string | null,
): PrintPreviewResult {
  const rendered = renderInvoicePreview(invoice, ctx.db.company, kind, copyLabel);
  return {
    doc_type: 'SALES_INVOICE',
    doc_id: invoice.id,
    doc_no: invoice.number,
    kind: rendered.kind,
    columns: rendered.columns,
    title: rendered.title,
    copy_label: rendered.copy_label,
    lines: rendered.lines,
    prototype: rendered.prototype,
  };
}

export const salesHandlers: HandlerTable = {
  sales_invoice_new_draft(ctx, _req) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const draft: InvoiceDraft = {
      draft_id: newDraftId(),
      business_date: ctx.db.anchor_date,
      customer_id: null,
      customer_name: 'Walk-in',
      customer_phone: '',
      salesperson_user_id: user.id,
      mechanic_id: null,
      vehicle_no: '',
      invoice_discount_bp: 0,
      invoice_discount_amount: 0,
      lines: [],
      tenders: [],
      notes: '',
    };
    return draft;
  },

  sales_invoice_save_draft(ctx, req) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const draft = structuredClone(req.draft);
    if (!draft.draft_id) draft.draft_id = newDraftId();
    return saveDraftRow(ctx, user, draft, ctx.now());
  },

  sales_invoice_list_drafts(ctx) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const seeAll = user.role_code === 'MANAGER' || user.role_code === 'OWNER';
    return ctx.db.sales_drafts
      .filter((d) => seeAll || d.user_id === user.id)
      .slice()
      .sort((a, b) => b.updated_at.localeCompare(a.updated_at))
      .map<SavedDraft>((d) => ({
        draft_id: d.draft_id,
        owner_user_id: d.user_id,
        owner_name: ctx.db.users.find((u) => u.id === d.user_id)?.full_name ?? '',
        updated_at: d.updated_at,
        draft: structuredClone(d.draft),
      }));
  },

  sales_invoice_validate(ctx, req) {
    requirePermission(ctx, 'sales.invoice.create');
    const prepared = prepare(ctx, req.draft);
    requireFloorApproval(ctx, req.draft, prepared);
    const lines = canSeeCost(ctx)
      ? prepared.lines
      : prepared.lines.map((l) => ({ ...l, cost_amount: undefined }));
    const out: InvoiceValidateResult = {
      lines,
      totals: prepared.totals,
      warnings: prepared.warnings,
      errors: prepared.errors,
    };
    return structuredClone(out);
  },

  sales_invoice_post(ctx, req) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');

    const existing = ctx.db.sales_invoices.find((i) => i.client_request_id === clientRequestId);
    if (existing) return cloneInvoice(existing, canSeeCost(ctx));

    const draft = structuredClone(req.draft);
    const prepared = prepare(ctx, draft);
    if (prepared.errors.length > 0) {
      fail('VALIDATION', prepared.errors[0]?.message ?? 'The invoice is not valid.', {
        errors: prepared.errors,
      });
    }
    requireFloorApproval(ctx, draft, prepared);

    const ack = new Set(req.acknowledged_warnings);
    const unacked = prepared.warnings.filter((w) => !ack.has(w.key));
    if (unacked.length > 0) {
      fail('VALIDATION', 'Acknowledge the warnings before posting.', { warnings: unacked });
    }

    const token = approvalTokenOf(draft, req.approval_token);
    const approval = approvalFor(ctx, token);
    if (prepared.belowFloor.length > 0 && token) {
      const record = ctx.db.approvals.find((a) => a.token === token);
      if (record) record.used = true;
    }

    const items = itemMap(ctx.db);
    const number = allocateNumber(ctx.db);
    const id = Math.max(0, ...ctx.db.sales_invoices.map((i) => i.id)) + 1;
    const totals = computeTotals(prepared.lines, draft, canSeeCost(ctx));
    const invoice: SalesInvoice = {
      id,
      number,
      business_date: draft.business_date,
      status: 'POSTED',
      customer_id: draft.customer_id,
      customer_name: draft.customer_name,
      customer_phone: draft.customer_phone,
      salesperson_user_id: user.id,
      mechanic_id: draft.mechanic_id,
      vehicle_no: draft.vehicle_no,
      invoice_discount_bp: draft.invoice_discount_bp,
      invoice_discount_amount: draft.invoice_discount_amount,
      lines: prepared.lines,
      tenders: draft.tenders,
      notes: draft.notes,
      totals,
      printed_count: 0,
      posted_at: new Date(ctx.now()).toISOString(),
      posted_by: user.code,
      approved_by: approval?.approver_name ?? null,
      void_reason: null,
      client_request_id: clientRequestId,
    };
    ctx.db.sales_invoices.push(invoice);
    ctx.db.sales_drafts = ctx.db.sales_drafts.filter((d) => d.draft_id !== draft.draft_id);

    for (const line of prepared.lines) {
      const item = items.get(line.item_id);
      if (!item?.is_stock) continue;
      const moveId = Math.max(0, ...ctx.db.stock_movements.map((m) => m.id)) + 1;
      ctx.db.stock_movements.push({
        id: moveId,
        item_id: line.item_id,
        business_date: draft.business_date,
        type: 'SALE',
        qty: -line.qty,
        unit_cost: item.last_cost,
        source_type: 'INVOICE',
        source_no: number,
        party_name: draft.customer_name,
        user_code: user.code,
      });
    }
    return cloneInvoice(invoice, canSeeCost(ctx));
  },

  sales_invoice_get(ctx, req) {
    requireSession(ctx);
    const invoice =
      req.id !== undefined
        ? ctx.db.sales_invoices.find((i) => i.id === req.id)
        : ctx.db.sales_invoices.find((i) => i.number === req.number);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    return cloneInvoice(invoice, canSeeCost(ctx));
  },

  sales_invoice_search(ctx, req) {
    requireSession(ctx);
    const q = (req.query ?? '').trim().toUpperCase();
    return ctx.db.sales_invoices
      .filter((i) => req.date === undefined || i.business_date === req.date)
      .filter(
        (i) =>
          q === '' ||
          i.number.toUpperCase().includes(q) ||
          i.customer_name.toUpperCase().includes(q),
      )
      .slice(-50)
      .reverse()
      .map((i) => cloneInvoice(i, canSeeCost(ctx)));
  },

  sales_invoice_print(ctx, req) {
    requireSession(ctx);
    const invoice = ctx.db.sales_invoices.find((i) => i.id === req.invoice_id);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    const kind: PrintKind = req.kind ?? 'DOT_MATRIX';
    const copyLabel = invoice.printed_count > 0 ? `COPY ${invoice.printed_count}` : null;
    invoice.printed_count += Math.max(1, req.copies ?? 1);
    return renderPrint(ctx, invoice, kind, copyLabel);
  },

  print_preview(ctx, req) {
    requireSession(ctx);
    if (req.doc_type !== 'SALES_INVOICE') {
      fail('NOT_FOUND', 'Only invoice previews exist in this slice.');
    }
    const invoice = ctx.db.sales_invoices.find((i) => i.id === req.doc_id);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    return renderPrint(ctx, invoice, req.kind ?? 'DOT_MATRIX', null);
  },
};
