import type {
  CashUp,
  CashUpDraft,
  DaySummary,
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
import { addDays } from '../../../format/date';
import { onHandMap, type DbState, type StoredUser } from '../db';
import { nextId, syncCustomer } from '../rules/ar';
import { computeTotals, divRoundHalfUp, normaliseLine } from '../rules/invoice';
import { renderGrnPreview, renderInvoicePreview } from '../rules/print';
import { writeAudit } from './audit';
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

function approvalFor(
  ctx: Ctx,
  token: string | null,
  action: string,
): { approver_name: string } | null {
  if (!token) return null;
  const record = ctx.db.approvals.find((a) => a.token === token && !a.used);
  if (!record) return null;
  if (record.action !== action) return null;
  if (record.expires_at <= new Date(ctx.now()).toISOString()) return null;
  const approver = ctx.db.users.find((u) => u.id === record.approver_id);
  return { approver_name: approver?.full_name ?? 'Supervisor' };
}

function requireFloorApproval(ctx: Ctx, draft: InvoiceDraft, prepared: Prepared): void {
  if (prepared.belowFloor.length === 0) return;
  const token = approvalTokenOf(draft);
  if (approvalFor(ctx, token, 'sales.invoice.price_below_cost')) return;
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

function invoicesOn(db: DbState, date: string, userId?: number): SalesInvoice[] {
  return db.sales_invoices.filter(
    (i) =>
      i.status === 'POSTED' &&
      i.business_date === date &&
      (userId === undefined || i.salesperson_user_id === userId),
  );
}

function receiptsOn(db: DbState, date: string, userId?: number) {
  return db.receipts.filter(
    (r) => r.business_date === date && (userId === undefined || r.user_id === userId),
  );
}

function tenderSum(invoice: SalesInvoice, kind: 'CASH' | 'CHEQUE' | 'CARD'): number {
  return invoice.tenders.reduce((a, t) => (t.kind === kind ? a + t.amount : a), 0);
}

/** Expected cash in the till for one user/day: cash tendered − change + cash receipts (F06-FR-040). */
function expectedCash(db: DbState, date: string, userId: number): number {
  const cash = invoicesOn(db, date, userId).reduce(
    (a, i) => a + tenderSum(i, 'CASH') - i.totals.change_given,
    0,
  );
  const cashReceipts = receiptsOn(db, date, userId).reduce(
    (a, r) => a + r.tenders.reduce((s, t) => (t.kind === 'CASH' ? s + t.amount : s), 0),
    0,
  );
  return cash + cashReceipts;
}

function daySummaryOf(db: DbState, date: string, userId?: number): DaySummary {
  const invoices = invoicesOn(db, date, userId);
  const receipts = receiptsOn(db, date, userId);
  const cash_sales = invoices.reduce((a, i) => a + tenderSum(i, 'CASH'), 0);
  const change = invoices.reduce((a, i) => a + i.totals.change_given, 0);
  const cash_receipts = receipts.reduce(
    (a, r) => a + r.tenders.reduce((s, t) => (t.kind === 'CASH' ? s + t.amount : s), 0),
    0,
  );
  return {
    business_date: date,
    user_id: userId ?? null,
    user_name: userId === undefined ? '' : (db.users.find((u) => u.id === userId)?.full_name ?? ''),
    invoice_count: invoices.length,
    gross_sales: invoices.reduce((a, i) => a + i.totals.gross, 0),
    net_sales: invoices.reduce((a, i) => a + i.totals.net_total, 0),
    cash_sales,
    credit_sales: invoices.reduce((a, i) => a + i.totals.on_account, 0),
    returns: 0,
    cheques: invoices.reduce((a, i) => a + tenderSum(i, 'CHEQUE'), 0),
    card: invoices.reduce((a, i) => a + tenderSum(i, 'CARD'), 0),
    receipts_on_account: receipts.reduce((a, r) => a + r.total, 0),
    cash_receipts,
    expected_cash: cash_sales - change + cash_receipts,
    available_users: [],
  };
}

const CASH_DENOMINATIONS = [
  500_000, 200_000, 100_000, 50_000, 10_000, 5_000, 2_000, 1_000, 500, 200, 100,
];

function canSeeAllDays(ctx: Ctx): boolean {
  return ctx.permissions.includes('reports.sales');
}

function consumeApproval(
  ctx: Ctx,
  token: string | undefined,
  action: string,
  source?: { type: string; id: number },
): string | null {
  if (!token) return null;
  const record = ctx.db.approvals.find((a) => a.token === token && !a.used);
  if (!record) return null;
  if (record.action !== action) return null;
  if (record.expires_at <= new Date(ctx.now()).toISOString()) return null;
  // A bound token is only good for the entity it was approved for.
  if (
    record.bound_id !== undefined &&
    (!source || source.id !== record.bound_id || source.type !== record.bound_type)
  )
    return null;
  record.used = true;
  const approver = ctx.db.users.find((u) => u.id === record.approver_id);
  return approver?.full_name ?? 'Supervisor';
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
    const approval = approvalFor(ctx, token, 'sales.invoice.price_below_cost');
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

    // F06 §7 step 5 / F10-FR-010: the on-account amount becomes a receivables open item + ledger debit.
    if (totals.on_account > 0 && draft.customer_id !== null) {
      const customer = ctx.db.customers.find((c) => c.id === draft.customer_id);
      const dueDays = customer?.credit_days ?? 30;
      ctx.db.ar_open_items.push({
        id: nextId(ctx.db.ar_open_items),
        customer_id: draft.customer_id,
        doc_type: 'INVOICE',
        doc_id: invoice.id,
        doc_no: number,
        doc_date: draft.business_date,
        due_date: addDays(draft.business_date, dueDays),
        original_amount: totals.on_account,
        open_amount: totals.on_account,
        status: 'OPEN',
        overdue_days: 0,
      });
      ctx.db.ar_entries.push({
        id: nextId(ctx.db.ar_entries),
        customer_id: draft.customer_id,
        business_date: draft.business_date,
        doc_type: 'INVOICE',
        doc_id: invoice.id,
        doc_no: number,
        description: `Invoice ${number}`,
        debit: totals.on_account,
        credit: 0,
        running_balance: 0,
      });
      syncCustomer(ctx.db, draft.customer_id, ctx.db.anchor_date);
    }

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

    // F15-FR-023: a mechanic on the invoice earns commission at posting (prototype: Pending).
    const commissionOn =
      ctx.db.settings.find((s) => s.key === 'commission.enabled')?.value !== false;
    const mechanic =
      draft.mechanic_id === null
        ? undefined
        : ctx.db.mechanics.find((m) => m.id === draft.mechanic_id);
    if (commissionOn && mechanic && mechanic.commission_bp > 0) {
      ctx.db.commission_entries.push({
        id: Math.max(0, ...ctx.db.commission_entries.map((e) => e.id)) + 1,
        mechanic_id: mechanic.id,
        business_date: draft.business_date,
        source_type: 'INVOICE',
        source_no: number,
        description: `Commission on ${number}`,
        base_amount: totals.net_total,
        amount: divRoundHalfUp(totals.net_total * mechanic.commission_bp, 10000),
        status: 'PENDING',
      });
    }

    writeAudit(ctx, 'POST', 'invoice', `${number} (${totals.net_total} cents)`);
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
    const result = ctx.db.sales_invoices.filter((i) => {
      if (req.date !== undefined && i.business_date !== req.date) return false;
      if (req.from !== undefined && i.business_date < req.from) return false;
      if (req.to !== undefined && i.business_date > req.to) return false;
      if (req.customer_id !== undefined && i.customer_id !== req.customer_id) return false;
      if (req.status !== undefined && i.status !== req.status) return false;
      if (req.min_amount !== undefined && i.totals.net_total < req.min_amount) return false;
      if (req.max_amount !== undefined && i.totals.net_total > req.max_amount) return false;
      if (
        q !== '' &&
        !i.number.toUpperCase().includes(q) &&
        !i.customer_name.toUpperCase().includes(q)
      )
        return false;
      return true;
    });
    return result
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id)
      .slice(0, Math.max(1, Math.min(req.limit ?? 100, 200)))
      .map((i) => cloneInvoice(i, canSeeCost(ctx)));
  },

  sales_invoice_void(ctx, req) {
    requirePermission(ctx, 'sales.invoice.void');
    const reason = req.reason.trim();
    if (reason === '') fail('VALIDATION', 'Enter a reason for voiding.', { field: 'reason' });
    if (req.client_request_id.trim() === '') fail('VALIDATION', 'Missing client request id.');

    const invoice = ctx.db.sales_invoices.find((i) => i.id === req.invoice_id);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    if (invoice.status === 'VOID') return cloneInvoice(invoice, canSeeCost(ctx));
    if (invoice.business_date !== ctx.db.anchor_date) {
      fail('VALIDATION', 'Only a same-day invoice can be voided (F06-FR-033).', {
        field: 'invoice_id',
      });
    }

    // F06-AC-007: a receipt allocated to the invoice blocks the void.
    const arItem = ctx.db.ar_open_items.find(
      (i) => i.doc_type === 'INVOICE' && i.doc_id === invoice.id,
    );
    if (arItem && arItem.open_amount !== arItem.original_amount) {
      fail(
        'VALIDATION',
        'A receipt is allocated to this invoice. Reverse the receipt first (F06-AC-007).',
        { field: 'invoice_id' },
      );
    }

    const user = requireSession(ctx);
    const items = itemMap(ctx.db);
    for (const line of invoice.lines) {
      const item = items.get(line.item_id);
      if (!item?.is_stock) continue;
      ctx.db.stock_movements.push({
        id: nextId(ctx.db.stock_movements),
        item_id: line.item_id,
        business_date: ctx.db.anchor_date,
        type: 'REVERSAL',
        qty: line.qty,
        unit_cost: item.last_cost,
        source_type: 'INVOICE_VOID',
        source_no: invoice.number,
        party_name: invoice.customer_name,
        user_code: user.code,
      });
    }

    if (invoice.totals.on_account > 0 && invoice.customer_id !== null) {
      if (arItem) {
        const credit = arItem.open_amount;
        arItem.open_amount = 0;
        ctx.db.ar_entries.push({
          id: nextId(ctx.db.ar_entries),
          customer_id: invoice.customer_id,
          business_date: ctx.db.anchor_date,
          doc_type: 'INVOICE_VOID',
          doc_id: invoice.id,
          doc_no: invoice.number,
          description: `Void ${invoice.number}`,
          debit: 0,
          credit,
          running_balance: 0,
        });
        syncCustomer(ctx.db, invoice.customer_id, ctx.db.anchor_date);
      }
    }

    invoice.status = 'VOID';
    invoice.void_reason = reason;
    writeAudit(ctx, 'VOID', 'invoice', `${invoice.number}: ${reason}`);
    return cloneInvoice(invoice, canSeeCost(ctx));
  },

  sales_day_summary(ctx, req) {
    const user = requireSession(ctx);
    if (!canSeeAllDays(ctx) && !ctx.permissions.includes('reports.sales.own_day')) {
      fail('FORBIDDEN', 'You do not have permission to see sales summaries.');
    }
    const all = canSeeAllDays(ctx);
    const date = all ? (req.date ?? ctx.db.anchor_date) : ctx.db.anchor_date;
    const userId = all ? req.user_id : user.id;
    const summary = daySummaryOf(ctx.db, date, userId);
    summary.available_users = all
      ? ctx.db.users
          .filter((u) => u.is_active)
          .map((u) => ({ id: u.id, code: u.code, full_name: u.full_name }))
      : [{ id: user.id, code: user.code, full_name: user.full_name }];
    return structuredClone(summary);
  },

  cash_up_create(ctx, req) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const all = canSeeAllDays(ctx);
    const date = all ? (req.business_date ?? ctx.db.anchor_date) : ctx.db.anchor_date;
    const userId = all && req.user_id !== undefined ? req.user_id : user.id;
    const target = ctx.db.users.find((u) => u.id === userId) ?? user;
    const draft: CashUpDraft = {
      business_date: date,
      user_id: target.id,
      user_name: target.full_name,
      expected_cash: expectedCash(ctx.db, date, target.id),
      denominations: CASH_DENOMINATIONS.map((value) => ({ value, count: 0 })),
      note: '',
    };
    return structuredClone(draft);
  },

  cash_up_post(ctx, req) {
    const user = requirePermission(ctx, 'sales.invoice.create');
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');
    const existing = ctx.db.cash_ups.find((c) => c.client_request_id === clientRequestId);
    if (existing) return structuredClone(existing);

    const all = canSeeAllDays(ctx);
    if (!all && req.draft.user_id !== user.id) {
      fail('FORBIDDEN', 'Cashiers can only cash up their own day.');
    }
    const counted = req.draft.denominations.reduce((a, d) => a + d.value * d.count, 0);
    const expected = expectedCash(ctx.db, req.draft.business_date, req.draft.user_id);
    const difference = counted - expected;
    let approvedBy: string | null = null;
    if (difference !== 0) {
      approvedBy = consumeApproval(ctx, req.approval_token, 'sales.cash_up.approve');
      if (!approvedBy) {
        fail('APPROVAL_REQUIRED', 'A cash difference needs a supervisor.', {
          action: 'sales.cash_up.approve',
          difference,
          expected,
          counted,
        });
      }
    }
    const cashUp: CashUp = {
      business_date: req.draft.business_date,
      user_id: req.draft.user_id,
      user_name: req.draft.user_name,
      expected_cash: expected,
      denominations: req.draft.denominations.map((d) => ({ ...d })),
      note: req.draft.note.trim(),
      counted_cash: counted,
      difference,
      approved_by: approvedBy,
      posted_at: new Date(ctx.now()).toISOString(),
      client_request_id: clientRequestId,
    };
    ctx.db.cash_ups.push(cashUp);
    return structuredClone(cashUp);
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
    if (req.doc_type === 'GRN') {
      const grn = ctx.db.grns.find((g) => g.id === req.doc_id);
      if (!grn) fail('NOT_FOUND', 'That GRN no longer exists.');
      return renderGrnPreview(grn, ctx.db.company, req.kind ?? 'DOT_MATRIX');
    }
    // An id of another document type must never show an invoice.
    if (req.doc_type !== 'SALES_INVOICE') {
      fail('NOT_IMPLEMENTED', 'The demo cannot show this document.');
    }
    const invoice = ctx.db.sales_invoices.find((i) => i.id === req.doc_id);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    return renderPrint(ctx, invoice, req.kind ?? 'DOT_MATRIX', null);
  },
};
