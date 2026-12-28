import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api/client';
import type { InvoiceDraft, InvoiceTotals } from '../../lib/api/types';
import { InvoiceState } from './invoice.state.svelte';

type ValidateResult = Awaited<ReturnType<typeof api.sales.validate>>;

function draft(): InvoiceDraft {
  return {
    draft_id: 'inv-1',
    business_date: '2026-12-28',
    customer_id: null,
    customer_name: 'Walk-in',
    customer_phone: '',
    salesperson_user_id: 1,
    mechanic_id: null,
    vehicle_no: '',
    invoice_discount_bp: 0,
    invoice_discount_amount: 0,
    lines: [
      {
        line_no: 1,
        item_id: 1,
        item_code: 'ITEM-1',
        description: 'Tail lamp bulb',
        qty: 1000,
        unit: 'PCS',
        unit_price: 19500,
        discount_bp: 0,
        discount_amount: 0,
        net_unit_price: 19500,
        amount: 19500,
      },
    ],
    tenders: [],
    notes: '',
  };
}

function resultFor(d: InvoiceDraft): ValidateResult {
  const net = d.lines.reduce((sum, l) => sum + (l.qty / 1000) * l.unit_price, 0);
  const totals: InvoiceTotals = {
    gross: net,
    line_discount_total: 0,
    invoice_discount: 0,
    tax_total: 0,
    rounding: 0,
    net_total: net,
    paid_total: 0,
    on_account: 0,
    change_given: 0,
    item_count: d.lines.length,
    qty_total: d.lines.reduce((sum, l) => sum + l.qty, 0),
  };
  return { lines: d.lines, totals, warnings: [], errors: [] };
}

describe('invoice totals before payment', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('settle waits for current totals when a quantity edit overtakes the first check', async () => {
    vi.useFakeTimers();
    // Every check takes 200 ms, longer than the 120 ms delay after a quantity edit.
    vi.spyOn(api.sales, 'validate').mockImplementation(
      (req) => new Promise((resolve) => setTimeout(() => resolve(resultFor(req.draft)), 200)),
    );
    const invoice = new InvoiceState({ draft: draft() }, () => undefined);

    const settled = invoice.settle();
    await invoice.setQty(1, 2000);
    await vi.runAllTimersAsync();
    await settled;

    expect(invoice.due).toBe(39000);
    await Promise.all([invoice.prefillCash(), vi.runAllTimersAsync()]);
    expect(invoice.draft?.tenders).toEqual([{ kind: 'CASH', amount: 39000 }]);
  });
});
