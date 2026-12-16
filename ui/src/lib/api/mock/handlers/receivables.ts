import type {
  ArEntry,
  CustomerCard,
  Receipt,
  ReceiptPostResult,
  ReceiptValidateResult,
} from '../../types';
import {
  computeAgeing,
  ledgerFor,
  nextId,
  openItemsFor,
  proposedAllocations,
  syncCustomer,
} from '../rules/ar';
import { writeAudit } from './audit';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

function receiptNumber(ctx: Ctx): string {
  const series = ctx.db.number_series.find((s) => s.doc_type === 'RECEIPT');
  if (!series) fail('CONFLICT', 'The receipt number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date(ctx.now()).toISOString();
  return number;
}

export const receivablesHandlers: HandlerTable = {
  customers_card(ctx, req) {
    requireSession(ctx);
    const customer = ctx.db.customers.find((c) => c.id === req.id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    const today = ctx.db.anchor_date;
    const open_items = openItemsFor(ctx.db, customer.id, today, false);
    const ledger = ledgerFor(ctx.db, customer.id);
    const open_total = open_items.reduce((a, i) => a + i.open_amount, 0);
    const overdue_total = open_items
      .filter((i) => i.open_amount > 0 && i.due_date < today)
      .reduce((a, i) => a + i.open_amount, 0);
    const invoices = ctx.db.sales_invoices
      .filter((i) => i.customer_id === customer.id)
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastInvoice = invoices[0];
    const receipts = ctx.db.receipts
      .filter((r) => r.customer_id === customer.id)
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastReceipt = receipts[0];
    const card: CustomerCard = {
      customer: structuredClone(customer),
      credit_available:
        customer.credit_limit > 0 ? Math.max(0, customer.credit_limit - customer.balance) : 0,
      open_total,
      overdue_total,
      open_items,
      ledger,
      last_invoice: lastInvoice
        ? {
            id: lastInvoice.id,
            number: lastInvoice.number,
            business_date: lastInvoice.business_date,
            net_total: lastInvoice.totals.net_total,
          }
        : null,
      last_receipt: lastReceipt
        ? {
            number: lastReceipt.number,
            business_date: lastReceipt.business_date,
            total: lastReceipt.total,
          }
        : null,
    };
    return structuredClone(card);
  },

  ar_open_items(ctx, req) {
    requireSession(ctx);
    if (!ctx.db.customers.some((c) => c.id === req.customer_id)) {
      fail('NOT_FOUND', 'That customer no longer exists.');
    }
    return structuredClone(
      openItemsFor(ctx.db, req.customer_id, ctx.db.anchor_date, req.include_settled ?? false),
    );
  },

  ar_ledger(ctx, req) {
    requireSession(ctx);
    if (!ctx.db.customers.some((c) => c.id === req.customer_id)) {
      fail('NOT_FOUND', 'That customer no longer exists.');
    }
    const rows: ArEntry[] = ledgerFor(ctx.db, req.customer_id, req.from, req.to);
    return structuredClone(rows);
  },

  ar_ageing(ctx, req) {
    requirePermission(ctx, 'reports.sales', 'receivables.receipt');
    const bucketsSetting = ctx.db.settings.find((s) => s.key === 'ageing.buckets');
    const boundaries = Array.isArray(bucketsSetting?.value)
      ? (bucketsSetting?.value as number[])
      : [30, 60, 90, 120];
    return structuredClone(computeAgeing(ctx.db, req.as_of ?? ctx.db.anchor_date, boundaries));
  },

  receipt_validate(ctx, req) {
    requirePermission(ctx, 'receivables.receipt');
    const customer = ctx.db.customers.find((c) => c.id === req.customer_id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    if (req.amount < 0) fail('VALIDATION', 'The receipt amount cannot be negative.');
    const open_total = ctx.db.ar_open_items
      .filter((i) => i.customer_id === customer.id && i.open_amount > 0)
      .reduce((a, i) => a + i.open_amount, 0);
    const { allocations, advance_amount } = proposedAllocations(ctx.db, customer.id, req.amount);
    const result: ReceiptValidateResult = {
      customer_id: customer.id,
      customer_name: customer.name,
      open_total,
      warnings: [],
      errors: [],
      allocations,
      advance_amount,
    };
    return structuredClone(result);
  },

  receipt_post(ctx, req) {
    const user = requirePermission(ctx, 'receivables.receipt');
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');

    const existing = ctx.db.receipts.find((r) => r.client_request_id === clientRequestId);
    const customer = ctx.db.customers.find((c) => c.id === req.customer_id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    if (existing) {
      return structuredClone<ReceiptPostResult>({
        receipt: existing,
        customer,
      });
    }

    const tenders = req.tenders.filter((t) => t.amount > 0);
    const total = tenders.reduce((a, t) => a + t.amount, 0);
    if (total <= 0) fail('VALIDATION', 'Enter a receipt amount.');

    const businessDate = req.business_date ?? ctx.db.anchor_date;
    if (businessDate > ctx.db.anchor_date)
      fail('VALIDATION', 'A receipt cannot be dated in the future.');
    const today = ctx.db.anchor_date;
    const { allocations, advance_amount } = proposedAllocations(ctx.db, customer.id, total);

    for (const allocation of allocations) {
      const item = ctx.db.ar_open_items.find((i) => i.id === allocation.open_item_id);
      if (item) item.open_amount -= allocation.proposed;
    }

    const number = receiptNumber(ctx);
    const id = nextId(ctx.db.receipts);
    const receipt: Receipt = {
      id,
      number,
      business_date: businessDate,
      customer_id: customer.id,
      customer_name: customer.name,
      user_id: user.id,
      tenders,
      total,
      applied_amount: total - advance_amount,
      advance_amount,
      note: (req.note ?? '').trim(),
      posted_at: new Date(ctx.now()).toISOString(),
      client_request_id: clientRequestId,
    };
    ctx.db.receipts.push(receipt);

    ctx.db.ar_entries.push({
      id: nextId(ctx.db.ar_entries),
      customer_id: customer.id,
      business_date: businessDate,
      doc_type: 'RECEIPT',
      doc_id: receipt.id,
      doc_no: receipt.number,
      description: `Receipt ${receipt.number}`,
      debit: 0,
      credit: total,
      running_balance: 0,
    });

    if (advance_amount > 0) {
      ctx.db.ar_open_items.push({
        id: nextId(ctx.db.ar_open_items),
        customer_id: customer.id,
        doc_type: 'ADVANCE',
        doc_id: receipt.id,
        doc_no: receipt.number,
        doc_date: businessDate,
        due_date: businessDate,
        original_amount: -advance_amount,
        open_amount: -advance_amount,
        status: 'OPEN',
        overdue_days: 0,
      });
    }

    syncCustomer(ctx.db, customer.id, today);
    writeAudit(ctx, 'POST', 'receipt', `${receipt.number} for ${customer.name}`);
    const updated = ctx.db.customers.find((c) => c.id === customer.id);
    return structuredClone<ReceiptPostResult>({
      receipt,
      customer: updated ?? customer,
    });
  },
};
