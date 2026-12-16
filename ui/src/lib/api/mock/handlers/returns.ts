import type {
  FieldError,
  SalesReturn,
  SalesReturnDraft,
  SalesReturnLine,
  SalesReturnValidateResult,
} from '../../types';
import { divRoundHalfUp } from '../rules/invoice';
import { nextId, syncCustomer } from '../rules/ar';
import { writeAudit } from './audit';
import { fail, requirePermission, type Ctx, type HandlerTable } from './context';

const PERMISSION = 'sales.return.create';

function allocateNumber(ctx: Ctx): string {
  const series = ctx.db.number_series.find((s) => s.doc_type === 'SALES_RETURN');
  if (!series) fail('CONFLICT', 'The sales return number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date(ctx.now()).toISOString();
  return number;
}

function alreadyReturned(ctx: Ctx, invoiceId: number): Map<number, number> {
  const map = new Map<number, number>();
  for (const row of ctx.db.sales_returns) {
    if (row.original_invoice_id !== invoiceId) continue;
    for (const line of row.lines) {
      map.set(line.item_id, (map.get(line.item_id) ?? 0) + line.return_qty);
    }
  }
  return map;
}

function compute(draft: SalesReturnDraft): { lines: SalesReturnLine[]; errors: FieldError[] } {
  const errors: FieldError[] = [];
  const lines = draft.lines.map((line, i) => {
    const lineNo = i + 1;
    const max = Math.max(0, line.sold_qty - line.already_returned);
    if (line.return_qty < 0) {
      errors.push({
        field: 'return_qty',
        line_no: lineNo,
        code: 'QTY_NEGATIVE',
        message: 'The return quantity cannot be negative.',
      });
    }
    if (line.return_qty > max) {
      errors.push({
        field: 'return_qty',
        line_no: lineNo,
        code: 'QTY_EXCEEDED',
        message: `Only ${max / 1000} can still be returned for ${line.item_code}.`,
      });
    }
    const return_qty = Math.max(0, Math.min(line.return_qty, max));
    return {
      ...line,
      line_no: lineNo,
      return_qty,
      amount: divRoundHalfUp(return_qty * line.net_unit_price, 1000),
    };
  });
  const net_total = lines.reduce((a, l) => a + l.amount, 0);
  if (net_total <= 0 && errors.length === 0) {
    errors.push({
      field: 'return_qty',
      code: 'NOTHING_TO_RETURN',
      message: 'Enter at least one return quantity.',
    });
  }
  if (draft.refund_method === 'ACCOUNT' && draft.customer_id === null) {
    errors.push({
      field: 'refund_method',
      code: 'ACCOUNT_REQUIRED',
      message: 'A credit to account needs an account customer.',
    });
  }
  return { lines, errors };
}

function costTotal(lines: SalesReturnLine[]): number {
  return lines.reduce((a, l) => a + divRoundHalfUp(l.unit_cost * l.return_qty, 1000), 0);
}

export const returnHandlers: HandlerTable = {
  sales_return_from_invoice(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const invoice = ctx.db.sales_invoices.find((i) => i.id === req.invoice_id);
    if (!invoice) fail('NOT_FOUND', 'That invoice no longer exists.');
    if (invoice.status !== 'POSTED') {
      fail('VALIDATION', 'Only a posted invoice can be returned.');
    }
    const returned = alreadyReturned(ctx, invoice.id);
    const lines: SalesReturnLine[] = invoice.lines.map((line, i) => {
      const already = returned.get(line.item_id) ?? 0;
      const fallbackCost = ctx.db.items.find((it) => it.id === line.item_id)?.last_cost ?? 0;
      const cost = line.cost_amount
        ? divRoundHalfUp(line.cost_amount * 1000, line.qty || 1)
        : fallbackCost;
      return {
        line_no: i + 1,
        original_line_no: line.line_no,
        original_line_id: null,
        item_id: line.item_id,
        item_code: line.item_code,
        description: line.description,
        unit: line.unit,
        sold_qty: line.qty,
        already_returned: already,
        return_qty: 0,
        unit_price: line.unit_price,
        net_unit_price: line.net_unit_price,
        amount: 0,
        condition: 'RESTOCK',
        unit_cost: cost,
      };
    });
    const draft: SalesReturnDraft = {
      return_id: null,
      business_date: ctx.db.anchor_date,
      original_invoice_id: invoice.id,
      original_invoice_no: invoice.number,
      customer_id: invoice.customer_id,
      customer_name: invoice.customer_name,
      reason: 'WRONG_PART',
      note: '',
      refund_method: invoice.totals.on_account > 0 ? 'ACCOUNT' : 'CASH',
      lines,
    };
    return structuredClone(draft);
  },

  sales_return_validate(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const { lines, errors } = compute(req.draft);
    const result: SalesReturnValidateResult = {
      lines,
      net_total: lines.reduce((a, l) => a + l.amount, 0),
      cost_total: costTotal(lines),
      refund_amount: lines.reduce((a, l) => a + l.amount, 0),
      errors,
      warnings: [],
    };
    return structuredClone(result);
  },

  sales_return_post(ctx, req) {
    const user = requirePermission(ctx, PERMISSION);
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');
    const existing = ctx.db.sales_returns.find((r) => r.client_request_id === clientRequestId);
    if (existing) return structuredClone(existing);

    const draft = req.draft;
    const { lines, errors } = compute(draft);
    if (errors.length > 0) {
      fail('VALIDATION', errors[0]?.message ?? 'The return is not valid.', { errors });
    }
    const invoice = ctx.db.sales_invoices.find((i) => i.id === draft.original_invoice_id);
    if (!invoice) fail('NOT_FOUND', 'The original invoice no longer exists.');
    if (invoice.status !== 'POSTED') {
      fail('VALIDATION', 'The original invoice was voided.');
    }

    const number = allocateNumber(ctx);
    const net_total = lines.reduce((a, l) => a + l.amount, 0);
    const id = nextId(ctx.db.sales_returns);
    const row: SalesReturn = {
      id,
      number,
      business_date: draft.business_date,
      status: 'POSTED',
      original_invoice_id: invoice.id,
      original_invoice_no: invoice.number,
      customer_id: draft.customer_id,
      customer_name: draft.customer_name,
      reason: draft.reason,
      note: draft.note.trim(),
      refund_method: draft.refund_method,
      refund_amount: net_total,
      net_total,
      cost_total: costTotal(lines),
      posted_at: new Date(ctx.now()).toISOString(),
      posted_by: user.code,
      client_request_id: clientRequestId,
      lines,
    };
    ctx.db.sales_returns.push(row);

    for (const line of lines) {
      if (line.return_qty <= 0) continue;
      const item = ctx.db.items.find((i) => i.id === line.item_id);
      if (!item?.is_stock) continue;
      ctx.db.stock_movements.push({
        id: nextId(ctx.db.stock_movements),
        item_id: line.item_id,
        business_date: draft.business_date,
        type: 'SALE_RETURN',
        qty: line.return_qty,
        unit_cost: line.unit_cost,
        source_type: 'SALES_RETURN',
        source_no: number,
        party_name: draft.customer_name,
        user_code: user.code,
      });
      if (line.condition === 'DAMAGED') {
        ctx.db.stock_movements.push({
          id: nextId(ctx.db.stock_movements),
          item_id: line.item_id,
          business_date: draft.business_date,
          type: 'ADJUST_OUT',
          qty: -line.return_qty,
          unit_cost: line.unit_cost,
          source_type: 'SALES_RETURN',
          source_no: number,
          party_name: draft.customer_name,
          user_code: user.code,
        });
      }
    }

    if (draft.refund_method === 'ACCOUNT' && draft.customer_id !== null) {
      ctx.db.ar_open_items.push({
        id: nextId(ctx.db.ar_open_items),
        customer_id: draft.customer_id,
        doc_type: 'CREDIT_NOTE',
        doc_id: row.id,
        doc_no: number,
        doc_date: draft.business_date,
        due_date: draft.business_date,
        original_amount: -net_total,
        open_amount: -net_total,
        status: 'OPEN',
        overdue_days: 0,
      });
      ctx.db.ar_entries.push({
        id: nextId(ctx.db.ar_entries),
        customer_id: draft.customer_id,
        business_date: draft.business_date,
        doc_type: 'CREDIT_NOTE',
        doc_id: row.id,
        doc_no: number,
        description: `Sales return ${number}`,
        debit: 0,
        credit: net_total,
        running_balance: 0,
      });
      syncCustomer(ctx.db, draft.customer_id, ctx.db.anchor_date);
    }

    writeAudit(ctx, 'POST', 'sales_return', `${number} against ${invoice.number}`);
    return structuredClone(row);
  },

  sales_return_list(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const q = (req.query ?? '').trim().toUpperCase();
    return ctx.db.sales_returns
      .filter((r) => {
        if (req.from !== undefined && r.business_date < req.from) return false;
        if (req.to !== undefined && r.business_date > req.to) return false;
        if (
          q !== '' &&
          !`${r.number} ${r.customer_name} ${r.original_invoice_no ?? ''}`.toUpperCase().includes(q)
        )
          return false;
        return true;
      })
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id)
      .slice(0, Math.max(1, Math.min(req.limit ?? 100, 200)))
      .map((r) => structuredClone(r));
  },
};
