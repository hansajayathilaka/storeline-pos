import { afterEach, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api/client';
import { ApiFault } from '../../lib/api/transport';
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
    await Promise.all([invoice.openPayment(), vi.runAllTimersAsync()]);
    expect(invoice.draft?.tenders).toEqual([{ kind: 'CASH', amount: 39000 }]);
  });
});

describe('totals follow the lines (F06-FR-009)', () => {
  afterEach(() => {
    vi.useRealTimers();
    vi.restoreAllMocks();
  });

  it('a slow answer from before an edit never replaces the newer totals', async () => {
    vi.useFakeTimers();
    const delays = [900, 50, 50];
    vi.spyOn(api.sales, 'validate').mockImplementation(
      (req) =>
        new Promise((resolve) =>
          setTimeout(() => resolve(resultFor(req.draft)), delays.shift() ?? 0),
        ),
    );
    const invoice = new InvoiceState({ draft: draft() }, () => undefined);

    void invoice.validate();
    await vi.advanceTimersByTimeAsync(10);
    await invoice.setQty(1, 2000);
    await vi.advanceTimersByTimeAsync(130);
    await invoice.setQty(1, 3000);
    await vi.runAllTimersAsync();

    expect(invoice.due).toBe(58500);
  });

  it('an answer from before a discount edit does not wipe the typed discount', async () => {
    vi.useFakeTimers();
    vi.spyOn(api.sales, 'validate').mockImplementation(
      (req) => new Promise((resolve) => setTimeout(() => resolve(resultFor(req.draft)), 100)),
    );
    const invoice = new InvoiceState({ draft: draft() }, () => undefined);

    void invoice.validate();
    await vi.advanceTimersByTimeAsync(50);
    await invoice.setDiscount(1, 0, 500);
    await vi.runAllTimersAsync();

    expect(invoice.draft?.lines[0]?.discount_amount).toBe(500);
  });
});

describe('going back from payment (F06-FR-022)', () => {
  afterEach(() => vi.restoreAllMocks());

  /** Like the server: a payment without an amount is refused, so there are no totals. */
  function server() {
    return vi
      .spyOn(api.sales, 'validate')
      .mockImplementation(({ draft: d }) =>
        d.tenders.some((x) => x.amount <= 0)
          ? Promise.reject(
              new ApiFault({ code: 'VALIDATION', message: 'A payment amount must be positive' }),
            )
          : Promise.resolve(resultFor(d)),
      );
  }

  async function atPayment(): Promise<InvoiceState> {
    const invoice = new InvoiceState({ draft: draft() }, () => undefined);
    await invoice.settle();
    await invoice.openPayment();
    return invoice;
  }

  async function changeQty(invoice: InvoiceState, qty: number): Promise<void> {
    await invoice.setQty(1, qty);
    await invoice.settle();
  }

  it('the pre-filled cash follows the new total', async () => {
    server();
    const invoice = await atPayment();
    await invoice.closePayment();
    await changeQty(invoice, 2000);
    await invoice.openPayment();

    expect(invoice.draft?.tenders).toEqual([{ kind: 'CASH', amount: 39000 }]);
  });

  it('a card payment without an amount does not freeze the net total', async () => {
    server();
    const invoice = await atPayment();
    await invoice.addTender('CARD');
    expect(invoice.error).not.toBe('');
    await invoice.closePayment();
    await changeQty(invoice, 2000);

    expect(invoice.due).toBe(39000);
    expect(invoice.error).toBe('');
  });

  it('typed payments stay, and are not part of a check while payment is closed', async () => {
    const validate = server();
    const invoice = await atPayment();
    await invoice.updateTender(0, { amount: 5000 });
    await invoice.closePayment();

    expect(invoice.draft?.tenders).toEqual([{ kind: 'CASH', amount: 5000 }]);
    expect(validate.mock.lastCall?.[0].draft.tenders).toEqual([]);
  });

  it('the amount on account is the rest of the new total', async () => {
    server();
    const invoice = await atPayment();
    await invoice.updateTender(0, { amount: 5000 });
    await invoice.addTender('ON_ACCOUNT');
    await invoice.closePayment();
    await changeQty(invoice, 2000);
    await invoice.openPayment();

    expect(invoice.draft?.tenders).toEqual([
      { kind: 'CASH', amount: 5000 },
      { kind: 'ON_ACCOUNT', amount: 34000 },
    ]);
  });

  it('a draft restored with the pre-filled cash still on it drops that cash', async () => {
    server();
    vi.spyOn(api.items, 'get').mockRejectedValue(new Error('not needed'));
    const saved = { ...draft(), tenders: [{ kind: 'CASH' as const, amount: 19500 }] };
    const invoice = new InvoiceState({ draft: saved }, () => undefined);
    await invoice.init();

    expect(invoice.draft?.tenders).toEqual([]);
  });
});
