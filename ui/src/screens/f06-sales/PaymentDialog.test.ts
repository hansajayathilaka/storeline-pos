import { fireEvent, render, screen, waitFor } from '@testing-library/svelte';
import { afterAll, afterEach, beforeAll, describe, expect, it, vi } from 'vitest';
import { api } from '../../lib/api/client';
import { ApiFault } from '../../lib/api/transport';
import type { InvoiceDraft, InvoiceTotals, SalesInvoice, Warning } from '../../lib/api/types';
import { keys } from '../../lib/keyboard/manager.svelte';
import { InvoiceState } from './invoice.state.svelte';
import PaymentDialog from './PaymentDialog.svelte';

const NEGATIVE: Warning = {
  code: 'NEGATIVE_STOCK',
  key: 'NEGATIVE_STOCK:7',
  message: 'Not enough stock',
  details: { item_id: 7, on_hand: 0, shortfall: 1000 },
};
const totals: InvoiceTotals = {
  gross: 5000,
  line_discount_total: 0,
  invoice_discount: 0,
  tax_total: 0,
  rounding: 0,
  net_total: 5000,
  paid_total: 5000,
  on_account: 0,
  change_given: 0,
  item_count: 1,
  qty_total: 1000,
};

function draft(): InvoiceDraft {
  return {
    draft_id: 'inv-1',
    business_date: '2026-12-30',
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
        item_id: 7,
        item_code: 'ITEM-7',
        description: 'Brake oil',
        qty: 1000,
        unit: 'PCS',
        unit_price: 5000,
        discount_bp: 0,
        discount_amount: 0,
        net_unit_price: 5000,
        amount: 5000,
      },
    ],
    tenders: [{ kind: 'CASH', amount: 5000 }],
    notes: '',
  };
}

const posted = { id: 1, number: 'INV-000001' } as SalesInvoice;

/** A server that refuses the post until the stock warning is acknowledged. */
function stockServer() {
  vi.spyOn(api.sales, 'validate').mockImplementation(({ draft: d }) =>
    Promise.resolve({ lines: d.lines, totals, warnings: [NEGATIVE], errors: [] }),
  );
  return vi.spyOn(api.sales, 'post').mockImplementation((req) =>
    req.acknowledged_warnings.includes(NEGATIVE.key)
      ? Promise.resolve(posted)
      : Promise.reject(
          new ApiFault({
            code: 'VALIDATION',
            message: 'Please acknowledge the warnings',
            details: { warnings: [NEGATIVE] },
          }),
        ),
  );
}

async function open(saved: Record<string, unknown> = { draft: draft() }) {
  const invoice = new InvoiceState(saved, () => undefined);
  await invoice.validate();
  const onposted = vi.fn();
  const onapproval = vi.fn();
  render(PaymentDialog, { invoice, onclose: vi.fn(), onposted, onapproval });
  return { invoice, onposted, onapproval, saved };
}

describe('payment dialog: a sale without stock (F05-FR-003, F06-FR-005)', () => {
  let detach: () => void;
  beforeAll(() => (detach = keys.attach(window)));
  afterAll(() => detach());
  afterEach(() => vi.restoreAllMocks());

  it('F5 says the invoice is not saved, and the focused button then accepts and posts', async () => {
    const post = stockServer();
    const { onposted } = await open();
    expect(screen.getByText('ITEM-7')).toBeInTheDocument();
    expect(screen.getByText('Short by 1')).toBeInTheDocument();

    await fireEvent.keyDown(document.body, { key: 'F5', bubbles: true });
    expect(await screen.findByText(/Invoice not saved yet/)).toBeInTheDocument();
    expect(onposted).not.toHaveBeenCalled();
    const accept = screen.getByRole('button', { name: /Accept warnings and post/ });
    await waitFor(() => expect(document.activeElement).toBe(accept));

    await fireEvent.click(accept);
    await waitFor(() => expect(onposted).toHaveBeenCalledOnce());
    expect(post).toHaveBeenCalledTimes(2);
  });

  it('a tender that cannot be read or was cleared is never posted', async () => {
    const post = stockServer();
    await open();
    const amount = screen.getAllByRole<HTMLInputElement>('textbox')[0]!;
    await fireEvent.input(amount, { target: { value: '12x50' } });
    await fireEvent.keyDown(amount, { key: 'F5', bubbles: true });
    expect(screen.getByText('Check the number')).toBeInTheDocument();
    await fireEvent.input(amount, { target: { value: '' } });
    await fireEvent.keyDown(amount, { key: 'Enter', ctrlKey: true, bubbles: true });
    expect(screen.getByText('Enter a value')).toBeInTheDocument();
    expect(amount).toHaveFocus();
    expect(post).not.toHaveBeenCalled();
  });

  it('one click on the main button accepts the shown warnings and posts', async () => {
    const post = stockServer();
    const { onposted } = await open();

    await fireEvent.click(screen.getByRole('button', { name: /Accept warnings and post/ }));

    await waitFor(() => expect(onposted).toHaveBeenCalledOnce());
    expect(post).toHaveBeenCalledOnce();
  });

  it('a posted invoice leaves no draft in the tab, so a restart starts a new one', async () => {
    stockServer();
    const { invoice, saved } = await open();
    invoice.acknowledge();

    expect((await invoice.post()).ok).toBe(true);
    await invoice.setNotes('late edit');

    expect(saved.draft).toBeUndefined();
    expect(saved.client_request_id).toBeUndefined();
  });
});

describe('payment dialog: supervisor approval (F06-FR-004, F06-AC-004)', () => {
  afterEach(() => vi.restoreAllMocks());

  it('names the refused line and sends the approval token with the next post', async () => {
    vi.spyOn(api.sales, 'validate').mockImplementation(({ draft: d }) =>
      Promise.resolve({ lines: d.lines, totals, warnings: [], errors: [] }),
    );
    const post = vi.spyOn(api.sales, 'post').mockImplementation((req) =>
      req.approval_token === 'APR-1'
        ? Promise.resolve(posted)
        : Promise.reject(
            new ApiFault({
              code: 'APPROVAL_REQUIRED',
              message: 'A supervisor approval is required to post this invoice',
              details: {
                errors: [
                  { field: 'unit_price', line_no: 1, code: 'PRICE_BELOW_COST', message: 'Low' },
                ],
              },
            }),
          ),
    );
    const { invoice } = await open();

    expect(await invoice.post()).toEqual({ ok: false, reason: 'approval' });
    expect(invoice.approval).toMatchObject({
      action: 'sales.invoice.price_below_cost',
      item: 'ITEM-7',
      price: 5000,
    });
    invoice.applyApproval('APR-1');

    expect((await invoice.post()).ok).toBe(true);
    expect(post).toHaveBeenCalledTimes(2);
  });
});
