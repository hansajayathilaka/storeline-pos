// BridgeTransport tests for F06 counter sales and F07 sales returns (slice 3). Each mapped command
// is checked against the backend calls it makes, the shape it sends (nested lines and tenders), and
// the shape it returns. Warnings are never acknowledged by the bridge, and a retry is idempotent.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendError,
  backendItem,
  backendRef,
  backendSalesInvoice,
  backendSalesReturn,
  backendSalesReturnLine,
  backendSalesReturnSummary,
  backendSalesSummary,
  backendSalesTender,
  backendSalesTotals,
  backendWarning,
} from './testing';
import type {
  InvoiceDraft,
  InvoiceLine,
  SalesInvoice,
  PrintPreviewResult,
  SavedDraft,
} from '../contract/documents';
import type { SalesReturn, SalesReturnDraft, SalesReturnValidateResult } from '../contract/p1';
import type { FieldError } from '../contract/common';
import type { SalesInvoiceDetail } from '../generated/SalesInvoiceDetail';

const NEW_ID = 'req-new';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

/** The bank list: one active bank for the cheque tenders. */
function withBanks(backend: FakeBackend): FakeBackend {
  return backend.on('refdata_list', (req) => ({
    entries:
      req.kind === 'BANK' ? [backendRef({ kind: 'BANK', id: 2, name: 'Bank of Ceylon' })] : [],
  }));
}

function line(over: Partial<InvoiceLine> = {}): InvoiceLine {
  return {
    line_no: 1,
    item_id: 5,
    item_code: 'BRK-001',
    description: 'Brake pad',
    qty: 2000,
    unit: 'PCS',
    unit_price: 50000,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: 50000,
    amount: 100000,
    ...over,
  };
}

function draft(over: Partial<InvoiceDraft> = {}): InvoiceDraft {
  return {
    draft_id: 'inv-42',
    business_date: '2026-12-16',
    customer_id: null,
    customer_name: '',
    customer_phone: '',
    salesperson_user_id: 1,
    mechanic_id: null,
    vehicle_no: '',
    invoice_discount_bp: 0,
    invoice_discount_amount: 0,
    lines: [line()],
    tenders: [],
    notes: '',
    ...over,
  };
}

/** A stored draft and its totals, as the save and validate calls answer. */
function savedDraftDetail(over: Partial<SalesInvoiceDetail> = {}): SalesInvoiceDetail {
  return backendSalesInvoice({ id: 42, status: 'DRAFT', ...over });
}

function postedDetail(over: Partial<SalesInvoiceDetail> = {}): SalesInvoiceDetail {
  return backendSalesInvoice({
    id: 42,
    number: 'INV-0042',
    status: 'POSTED',
    posted_at: '2026-12-16T09:00:00Z',
    ...over,
  });
}

/** A warning the backend reports for a sale that would take stock below zero. */
const NEGATIVE = backendWarning({
  code: 'NEGATIVE_STOCK',
  key: 'NEGATIVE_STOCK:5',
  message: 'This sale takes BRK-001 below zero',
  details: { item_id: 5, on_hand: 0, short: 2000 },
});

describe('sales_invoice_new_draft', () => {
  it('sends the request id and reads the backend draft as a UI draft', async () => {
    const backend = new FakeBackend().on('sales_invoice_new_draft', () =>
      savedDraftDetail({ lines: [], salesperson_user_id: 1 }),
    );

    const res = await bridge(backend).call<unknown, InvoiceDraft>('sales_invoice_new_draft', {
      client_request_id: 'draft-A',
    });

    expect(backend.requestsFor('sales_invoice_new_draft')).toEqual([
      { client_request_id: 'draft-A' },
    ]);
    expect(res).toMatchObject({
      draft_id: 'inv-42',
      business_date: '2026-12-16',
      salesperson_user_id: 1,
      lines: [],
      tenders: [],
    });
  });

  it('a replayed call with the same request id reaches the backend with the same key, so the backend answers the stored draft', async () => {
    const backend = new FakeBackend().on('sales_invoice_new_draft', () => savedDraftDetail());
    const b = bridge(backend);

    const first = await b.call<unknown, InvoiceDraft>('sales_invoice_new_draft', {
      client_request_id: 'draft-A',
    });
    const second = await b.call<unknown, InvoiceDraft>('sales_invoice_new_draft', {
      client_request_id: 'draft-A',
    });

    expect(backend.requestsFor('sales_invoice_new_draft')).toEqual([
      { client_request_id: 'draft-A' },
      { client_request_id: 'draft-A' },
    ]);
    expect(second.draft_id).toBe(first.draft_id);
  });

  it('without a request id the bridge makes one', async () => {
    const backend = new FakeBackend().on('sales_invoice_new_draft', () => savedDraftDetail());

    await bridge(backend).call('sales_invoice_new_draft', {});

    expect(backend.requestsFor('sales_invoice_new_draft')).toEqual([{ client_request_id: NEW_ID }]);
  });
});

describe('sales_invoice_save_draft', () => {
  it('sends a customer sale as the customer id, with nested lines and a discount in one unit only', async () => {
    const backend = new FakeBackend().on('sales_invoice_save_draft', () =>
      savedDraftDetail({ customer_id: 11, customer_name: 'Nimal Fernando' }),
    );

    const res = await bridge(backend).call<unknown, { draft: InvoiceDraft }>(
      'sales_invoice_save_draft',
      {
        draft: draft({
          customer_id: 11,
          customer_name: 'Nimal Fernando',
          invoice_discount_bp: 500,
          invoice_discount_amount: 0,
          notes: 'Counter',
          lines: [
            line({ discount_bp: 1000, discount_amount: 0 }),
            line({ line_no: 2, item_id: 6, discount_bp: 0, discount_amount: 2500 }),
          ],
          tenders: [{ kind: 'CASH', amount: 100000, reference: 'R1' }],
        }),
      },
    );

    expect(backend.requestsFor('sales_invoice_save_draft')).toEqual([
      {
        invoice_id: 42,
        header: {
          customer_id: 11,
          salesperson_user_id: 1,
          notes: 'Counter',
          invoice_discount_bp: 500,
        },
        lines: [
          {
            item_id: 5,
            description: 'Brake pad',
            qty: 2000,
            unit_price: 50000,
            discount_bp: 1000,
          },
          {
            item_id: 6,
            description: 'Brake pad',
            qty: 2000,
            unit_price: 50000,
            discount_amount: 2500,
          },
        ],
        tenders: [{ kind: 'CASH', amount: 100000, reference: 'R1' }],
      },
    ]);
    expect(res).toMatchObject({ draft_id: 'inv-42', owner_name: 'Owner' });
  });

  it('sends a walk-in sale as the typed name and phone, and the cents discount when there is no percent', async () => {
    const backend = new FakeBackend().on('sales_invoice_save_draft', () => savedDraftDetail());

    await bridge(backend).call('sales_invoice_save_draft', {
      draft: draft({
        customer_name: '  Walk-in buyer ',
        customer_phone: '0770000000',
        invoice_discount_amount: 3000,
      }),
    });

    const [req] = backend.requestsFor('sales_invoice_save_draft') as Array<{
      header: Record<string, unknown>;
    }>;
    expect(req?.header).toEqual({
      customer_name: 'Walk-in buyer',
      customer_phone: '0770000000',
      salesperson_user_id: 1,
      notes: '',
      invoice_discount: 3000,
    });
    expect(req?.header).not.toHaveProperty('customer_id');
  });

  it('sends a cheque tender with the bank id from the bank list', async () => {
    const backend = withBanks(new FakeBackend()).on('sales_invoice_save_draft', () =>
      savedDraftDetail(),
    );

    await bridge(backend).call('sales_invoice_save_draft', {
      draft: draft({
        tenders: [
          {
            kind: 'CHEQUE',
            amount: 100000,
            cheque: {
              bank: 'Bank of Ceylon',
              branch: 'Kandy',
              cheque_no: '004512',
              cheque_date: '2026-12-20',
            },
          },
        ],
      }),
    });

    const [req] = backend.requestsFor('sales_invoice_save_draft') as Array<{
      tenders: unknown[];
    }>;
    expect(req?.tenders).toEqual([
      {
        kind: 'CHEQUE',
        amount: 100000,
        cheque: { bank_id: 2, branch: 'Kandy', cheque_no: '004512', cheque_date: '2026-12-20' },
      },
    ]);
  });

  it('refuses a cheque bank that is not in the active list, before any save', async () => {
    const backend = withBanks(new FakeBackend()).on('sales_invoice_save_draft', () =>
      savedDraftDetail(),
    );

    const err = await bridge(backend)
      .call('sales_invoice_save_draft', {
        draft: draft({
          tenders: [
            {
              kind: 'CHEQUE',
              amount: 100000,
              cheque: {
                bank: 'Unknown Bank',
                branch: '',
                cheque_no: '1',
                cheque_date: '2026-12-20',
              },
            },
          ],
        }),
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'tenders' } });
    expect(backend.count('sales_invoice_save_draft')).toBe(0);
  });

  it('refuses a draft id that is not an invoice draft, with no backend call', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('sales_invoice_save_draft', { draft: draft({ draft_id: 'grn-3' }) })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'draft_id' } });
    expect(backend.calls).toHaveLength(0);
  });
});

describe('sales_invoice_list_drafts', () => {
  it('lists the backend drafts, each read in full so it can resume', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_list_drafts', () => ({
        drafts: [backendSalesSummary({ id: 42, status: 'DRAFT', number: null })],
      }))
      .on('sales_invoice_get', () => savedDraftDetail({ customer_name: 'Nimal Fernando' }));

    const res = await bridge(backend).call<unknown, SavedDraft[]>('sales_invoice_list_drafts', {});

    expect(res).toHaveLength(1);
    expect(res[0]).toMatchObject({
      draft_id: 'inv-42',
      owner_name: 'Owner',
      draft: { draft_id: 'inv-42', lines: [{ item_code: 'BRK-001' }] },
    });
    expect(backend.requestsFor('sales_invoice_get')).toEqual([{ invoice_id: 42 }]);
  });
});

describe('sales_invoice_validate', () => {
  it('saves the draft, then reads the backend totals, lines, warnings and errors; nothing is acknowledged', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_save_draft', () => savedDraftDetail())
      .on('sales_invoice_validate', () => ({
        totals: backendSalesTotals({ net_total: 100000, qty_count: 2000 }),
        warnings: [NEGATIVE],
        errors: [],
      }));

    const res = await bridge(backend).call<unknown, Record<string, unknown>>(
      'sales_invoice_validate',
      { draft: draft(), acknowledged_warnings: [] },
    );

    expect(backend.sent()).toEqual(['sales_invoice_save_draft', 'sales_invoice_validate']);
    expect(backend.requestsFor('sales_invoice_validate')).toEqual([{ invoice_id: 42 }]);
    expect(res).toMatchObject({
      totals: { net_total: 100000, qty_total: 2000, item_count: 1 },
      warnings: [NEGATIVE],
      errors: [],
      lines: [{ item_code: 'BRK-001', amount: 100000 }],
    });
  });
});

describe('sales_invoice_post', () => {
  const postedOk = () => ({ invoice: postedDetail(), copies: 1, warnings: [] });

  it('a post refused for unacknowledged warnings returns them in the fault; the confirmed keys are then sent and the sale posts', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_get', () => savedDraftDetail())
      .on('sales_invoice_save_draft', () => savedDraftDetail())
      .on('sales_invoice_post', (req) => {
        if (req.acknowledged_warnings.length === 0) {
          throw backendError('VALIDATION', 'Please acknowledge the warnings', {
            warnings: [NEGATIVE],
          });
        }
        return postedOk();
      });
    const b = bridge(backend);

    const refused = await b
      .call('sales_invoice_post', {
        draft: draft(),
        acknowledged_warnings: [],
        client_request_id: 'post-1',
      })
      .catch((e: unknown) => e);
    expect(refused).toBeInstanceOf(ApiFault);
    expect(refused).toMatchObject({ code: 'VALIDATION', details: { warnings: [NEGATIVE] } });

    const posted = await b.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: draft(),
      acknowledged_warnings: ['NEGATIVE_STOCK:5'],
      client_request_id: 'post-1',
    });

    expect(backend.requestsFor('sales_invoice_post')).toEqual([
      {
        client_request_id: 'post-1',
        invoice_id: 42,
        acknowledged_warnings: [],
        tax_invoice: false,
      },
      {
        client_request_id: 'post-1',
        invoice_id: 42,
        acknowledged_warnings: ['NEGATIVE_STOCK:5'],
        tax_invoice: false,
      },
    ]);
    expect(posted).toMatchObject({ id: 42, number: 'INV-0042', status: 'POSTED' });
  });

  it('a retry of a posted invoice is not saved again; the same request id gets the stored result', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_get', () => postedDetail())
      .on('sales_invoice_post', postedOk);

    const res = await bridge(backend).call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: draft({ draft_id: 'inv-42' }),
      acknowledged_warnings: [],
      client_request_id: 'post-1',
    });

    expect(backend.count('sales_invoice_save_draft')).toBe(0);
    expect(backend.count('sales_invoice_validate')).toBe(0);
    expect(backend.requestsFor('sales_invoice_post')).toEqual([
      {
        client_request_id: 'post-1',
        invoice_id: 42,
        acknowledged_warnings: [],
        tax_invoice: false,
      },
    ]);
    expect(res.number).toBe('INV-0042');
  });

  it('one approval token goes to the one rule the validation reports (price below cost)', async () => {
    const belowCost: FieldError = {
      field: 'unit_price',
      line_no: 1,
      code: 'PRICE_BELOW_COST',
      message: 'The price is below cost',
    };
    const backend = new FakeBackend()
      .on('sales_invoice_get', () => savedDraftDetail())
      .on('sales_invoice_save_draft', () => savedDraftDetail())
      .on('sales_invoice_validate', () => ({
        totals: backendSalesTotals(),
        warnings: [],
        errors: [belowCost],
      }))
      .on('sales_invoice_post', postedOk);

    await bridge(backend).call('sales_invoice_post', {
      draft: draft(),
      acknowledged_warnings: [],
      client_request_id: 'post-1',
      approval_token: 'APR-7',
    });

    expect(backend.requestsFor('sales_invoice_post')[0]).toMatchObject({
      price_approval_token: 'APR-7',
    });
    expect(backend.requestsFor('sales_invoice_post')[0]).not.toHaveProperty(
      'discount_approval_token',
    );
  });

  it('two rules needing approval with one token are refused before the post', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_get', () => savedDraftDetail())
      .on('sales_invoice_save_draft', () => savedDraftDetail())
      .on('sales_invoice_validate', () => ({
        totals: backendSalesTotals(),
        warnings: [],
        errors: [
          { field: 'unit_price', line_no: 1, code: 'PRICE_BELOW_COST', message: 'below cost' },
          { field: 'invoice_discount', code: 'DISCOUNT_ABOVE_MAX', message: 'too high' },
        ],
      }))
      .on('sales_invoice_post', postedOk);

    const err = await bridge(backend)
      .call('sales_invoice_post', {
        draft: draft(),
        acknowledged_warnings: [],
        client_request_id: 'post-1',
        approval_token: 'APR-7',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'approval_token' } });
    expect(backend.count('sales_invoice_post')).toBe(0);
  });

  it('a backend refusal passes through with its code (no sale is posted)', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_get', () => postedDetail())
      .on('sales_invoice_post', () => {
        throw backendError('PERIOD_CLOSED', 'The period is closed');
      });

    const err = await bridge(backend)
      .call('sales_invoice_post', {
        draft: draft({ draft_id: 'inv-42' }),
        acknowledged_warnings: [],
        client_request_id: 'post-1',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'PERIOD_CLOSED' });
  });
});

describe('sales_invoice_get, search and void', () => {
  it('reads a posted invoice by id as a UI invoice', async () => {
    const backend = new FakeBackend().on('sales_invoice_get', () =>
      postedDetail({ tenders: [backendSalesTender({ kind: 'CASH', amount: 100000 })] }),
    );

    const res = await bridge(backend).call<unknown, SalesInvoice>('sales_invoice_get', { id: 42 });

    expect(res).toMatchObject({
      id: 42,
      number: 'INV-0042',
      status: 'POSTED',
      totals: { net_total: 100000, qty_total: 2000, item_count: 1 },
      tenders: [{ kind: 'CASH', amount: 100000 }],
    });
  });

  it('refuses a draft when a posted invoice is asked for', async () => {
    const backend = new FakeBackend().on('sales_invoice_get', () => savedDraftDetail());

    const err = await bridge(backend)
      .call('sales_invoice_get', { id: 42 })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'NOT_FOUND' });
  });

  it('finds an invoice by its number: a search for it, then the exact match is read', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_search', () => ({
        rows: [
          backendSalesSummary({ id: 42, number: 'INV-0042' }),
          backendSalesSummary({ id: 43, number: 'INV-0043' }),
        ],
      }))
      .on('sales_invoice_get', () => postedDetail());

    const res = await bridge(backend).call<unknown, SalesInvoice>('sales_invoice_get', {
      number: 'INV-0042',
    });

    expect(backend.requestsFor('sales_invoice_search')).toEqual([
      { number: 'INV-0042', limit: 50 },
    ]);
    expect(backend.requestsFor('sales_invoice_get')).toEqual([{ invoice_id: 42 }]);
    expect(res.number).toBe('INV-0042');
  });

  it('an invoice number with no exact match is NOT_FOUND', async () => {
    const backend = new FakeBackend().on('sales_invoice_search', () => ({
      rows: [backendSalesSummary({ id: 43, number: 'INV-00430' })],
    }));

    const err = await bridge(backend)
      .call('sales_invoice_get', { number: 'INV-0043' })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'NOT_FOUND', message: 'No invoice is numbered INV-0043.' });
  });

  it('searches by query (the number), date, amount, status and customer, and reads each row in full; drafts are not listed', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_search', () => ({
        rows: [
          backendSalesSummary({ id: 42, number: 'INV-0042' }),
          backendSalesSummary({ id: 50, number: null, status: 'DRAFT' }),
        ],
      }))
      .on('sales_invoice_get', () => postedDetail());

    const res = await bridge(backend).call<unknown, SalesInvoice[]>('sales_invoice_search', {
      query: ' 42 ',
      date: '2026-12-16',
      customer_id: 11,
      min_amount: 1000,
      max_amount: 500000,
      status: 'POSTED',
      limit: 20,
    });

    expect(backend.requestsFor('sales_invoice_search')).toEqual([
      {
        number: '42',
        from: '2026-12-16',
        to: '2026-12-16',
        customer_id: 11,
        amount_min: 1000,
        amount_max: 500000,
        status: 'POSTED',
        limit: 20,
      },
    ]);
    expect(res.map((i) => i.number)).toEqual(['INV-0042']);
    expect(backend.count('sales_invoice_get')).toBe(1);
  });

  it('a void sends the invoice id and the reason, and returns the voided invoice', async () => {
    const backend = new FakeBackend().on('sales_invoice_void', () =>
      postedDetail({
        status: 'VOID',
        void_reason: 'Customer returned it',
        voided_at: '2026-12-16T11:00:00Z',
      }),
    );

    const res = await bridge(backend).call<unknown, SalesInvoice>('sales_invoice_void', {
      invoice_id: 42,
      reason: 'Customer returned it',
      client_request_id: 'void-1',
    });

    expect(backend.requestsFor('sales_invoice_void')).toEqual([
      { invoice_id: 42, reason: 'Customer returned it' },
    ]);
    expect(res).toMatchObject({ status: 'VOID', void_reason: 'Customer returned it' });
  });

  it('a void with a short reason passes the backend refusal through', async () => {
    const backend = new FakeBackend().on('sales_invoice_void', () => {
      throw backendError('VALIDATION', 'Give a reason of at least 3 characters', {
        field: 'reason',
      });
    });

    const err = await bridge(backend)
      .call('sales_invoice_void', { invoice_id: 42, reason: 'no', client_request_id: 'void-1' })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'reason' } });
  });
});

describe('sales_invoice_print', () => {
  it('prints the stored invoice as a preview with its number and the lines of the text', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_print', () => ({ content: 'Storeline\nINV-0042\n', copy_no: 1 }))
      .on('sales_invoice_get', () => postedDetail());

    const res = await bridge(backend).call<unknown, PrintPreviewResult>('sales_invoice_print', {
      invoice_id: 42,
    });

    expect(res).toMatchObject({
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      doc_no: 'INV-0042',
      kind: 'DOT_MATRIX',
      lines: ['Storeline', 'INV-0042'],
      copy_label: null,
      prototype: false,
    });
  });

  it('a reprint is labelled as a copy', async () => {
    const backend = new FakeBackend()
      .on('sales_invoice_print', () => ({ content: 'INV-0042', copy_no: 2 }))
      .on('sales_invoice_get', () => postedDetail());

    const res = await bridge(backend).call<unknown, PrintPreviewResult>('sales_invoice_print', {
      invoice_id: 42,
      kind: 'THERMAL',
    });

    expect(res).toMatchObject({ kind: 'THERMAL', copy_label: 'Copy 2' });
  });
});

describe('sales returns', () => {
  it('a return from an invoice is a backend draft: its lines carry the invoice line id and the item unit', async () => {
    const backend = new FakeBackend()
      .on('sales_return_from_invoice', () => backendSalesReturn({ id: 9 }))
      .on('items_get', () => backendItem({ id: 5, unit: 'PCS' }));

    const res = await bridge(backend).call<unknown, SalesReturnDraft>('sales_return_from_invoice', {
      invoice_id: 42,
    });

    expect(backend.requestsFor('sales_return_from_invoice')).toEqual([
      { client_request_id: NEW_ID, invoice_id: 42 },
    ]);
    expect(res).toMatchObject({
      return_id: 9,
      original_invoice_id: 42,
      original_invoice_no: 'INV-0042',
      reason: 'DEFECTIVE',
      refund_method: 'CASH',
      lines: [
        {
          original_line_id: 301,
          item_code: 'BRK-001',
          unit: 'PCS',
          sold_qty: 2000,
          already_returned: 0,
          return_qty: 1000,
          condition: 'RESTOCK',
          unit_cost: 0,
        },
      ],
    });
  });

  it('validate saves the lines as "from this invoice line, this quantity" and then reads the totals; the refund is the net total', async () => {
    const backend = new FakeBackend()
      .on('sales_return_save_draft', () => backendSalesReturn({ id: 9, net_total: 50000 }))
      .on('sales_return_validate', () => ({
        net_total: 50000,
        cost_total: null,
        warnings: [],
        errors: [],
      }))
      .on('items_get', () => backendItem({ id: 5, unit: 'PCS' }));

    const draftIn: SalesReturnDraft = {
      return_id: 9,
      business_date: '2026-12-16',
      original_invoice_id: 42,
      original_invoice_no: 'INV-0042',
      customer_id: null,
      customer_name: '',
      reason: 'DEFECTIVE',
      note: '',
      refund_method: 'CASH',
      lines: [
        {
          line_no: 1,
          original_line_no: null,
          original_line_id: 301,
          item_id: 5,
          item_code: 'BRK-001',
          description: 'Brake pad',
          unit: 'PCS',
          sold_qty: 2000,
          already_returned: 0,
          return_qty: 1000,
          unit_price: 50000,
          net_unit_price: 50000,
          amount: 0,
          condition: 'RESTOCK',
          unit_cost: 0,
        },
      ],
    };

    const res = await bridge(backend).call<unknown, SalesReturnValidateResult>(
      'sales_return_validate',
      { draft: draftIn },
    );

    expect(backend.requestsFor('sales_return_save_draft')).toEqual([
      {
        return_id: 9,
        business_date: '2026-12-16',
        reason_code: 'DEFECTIVE',
        reason_note: '',
        refund_method: 'CASH',
        lines: [{ original_line_id: 301, qty: 1000, condition: 'RESTOCK' }],
      },
    ]);
    expect(backend.requestsFor('sales_return_validate')).toEqual([{ return_id: 9 }]);
    expect(res).toMatchObject({
      net_total: 50000,
      refund_amount: 50000,
      cost_total: 0,
      errors: [],
    });
  });

  it('a return line that comes from no invoice line is refused before any save', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('sales_return_validate', {
        draft: {
          return_id: 9,
          business_date: '2026-12-16',
          original_invoice_id: 42,
          original_invoice_no: 'INV-0042',
          customer_id: null,
          customer_name: '',
          reason: 'OTHER',
          note: '',
          refund_method: 'CASH',
          lines: [
            {
              ...backendSalesReturnLine(),
              line_no: 1,
              original_line_no: null,
              original_line_id: null,
              unit: 'PCS',
              sold_qty: null,
              already_returned: 0,
              return_qty: 1000,
              unit_price: 50000,
              net_unit_price: 50000,
              amount: 0,
              condition: 'RESTOCK',
              unit_cost: 0,
              item_code: 'BRK-001',
            },
          ],
        },
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'lines' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('a draft with no backend return id is refused before any call', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('sales_return_validate', {
        draft: {
          return_id: null,
          business_date: '2026-12-16',
          original_invoice_id: 42,
          original_invoice_no: 'INV-0042',
          customer_id: null,
          customer_name: '',
          reason: 'OTHER',
          note: '',
          refund_method: 'CASH',
          lines: [],
        },
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'return_id' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('a post refused for warnings returns them; the confirmed keys are then sent; an approval token is passed through', async () => {
    const warning = backendWarning({
      code: 'RETURN_LATE',
      key: 'RETURN_LATE',
      message: 'Late return',
    });
    const postedReturn = backendSalesReturn({
      id: 9,
      status: 'POSTED',
      number: 'RET-0009',
      net_total: 50000,
    });
    const backend = new FakeBackend()
      .on('sales_return_get', () => backendSalesReturn({ id: 9, status: 'DRAFT' }))
      .on('sales_return_save_draft', () => backendSalesReturn({ id: 9 }))
      .on('sales_return_post', (req) => {
        if (req.acknowledged_warnings.length === 0) {
          throw backendError('VALIDATION', 'Please acknowledge the warnings', {
            warnings: [warning],
          });
        }
        return { sales_return: postedReturn, journal_number: 'JV-1', warnings: [warning] };
      })
      .on('items_get', () => backendItem({ id: 5, unit: 'PCS' }));
    const b = bridge(backend);
    const draftIn: SalesReturnDraft = {
      return_id: 9,
      business_date: '2026-12-16',
      original_invoice_id: 42,
      original_invoice_no: 'INV-0042',
      customer_id: null,
      customer_name: '',
      reason: 'DEFECTIVE',
      note: '',
      refund_method: 'CASH',
      lines: [
        {
          line_no: 1,
          original_line_no: null,
          original_line_id: 301,
          item_id: 5,
          item_code: 'BRK-001',
          description: 'Brake pad',
          unit: 'PCS',
          sold_qty: 2000,
          already_returned: 0,
          return_qty: 1000,
          unit_price: 50000,
          net_unit_price: 50000,
          amount: 50000,
          condition: 'RESTOCK',
          unit_cost: 0,
        },
      ],
    };

    const refused = await b
      .call('sales_return_post', { draft: draftIn, client_request_id: 'ret-1' })
      .catch((e: unknown) => e);
    expect(refused).toMatchObject({ code: 'VALIDATION', details: { warnings: [warning] } });

    const posted = await b.call<unknown, SalesReturn>('sales_return_post', {
      draft: draftIn,
      client_request_id: 'ret-1',
      acknowledged_warnings: ['RETURN_LATE'],
      approval_token: 'APR-9',
    });

    const posts = backend.requestsFor('sales_return_post');
    expect(posts[0]).toEqual({
      return_id: 9,
      client_request_id: 'ret-1',
      acknowledged_warnings: [],
    });
    expect(posts[1]).toEqual({
      return_id: 9,
      client_request_id: 'ret-1',
      acknowledged_warnings: ['RETURN_LATE'],
      approval_token: 'APR-9',
    });
    expect(posted).toMatchObject({
      id: 9,
      number: 'RET-0009',
      status: 'POSTED',
      refund_amount: 50000,
    });
  });

  it('a posted return is not saved again on a retry', async () => {
    const backend = new FakeBackend()
      .on('sales_return_get', () =>
        backendSalesReturn({ id: 9, status: 'POSTED', number: 'RET-0009' }),
      )
      .on('sales_return_post', () => ({
        sales_return: backendSalesReturn({ id: 9, status: 'POSTED', number: 'RET-0009' }),
        journal_number: 'JV-1',
        warnings: [],
      }))
      .on('items_get', () => backendItem({ id: 5, unit: 'PCS' }));

    await bridge(backend).call('sales_return_post', {
      draft: {
        return_id: 9,
        business_date: '2026-12-16',
        original_invoice_id: 42,
        original_invoice_no: 'INV-0042',
        customer_id: null,
        customer_name: '',
        reason: 'DEFECTIVE',
        note: '',
        refund_method: 'CASH',
        lines: [],
      },
      client_request_id: 'ret-1',
    });

    expect(backend.count('sales_return_save_draft')).toBe(0);
    expect(backend.count('sales_return_post')).toBe(1);
  });

  it('the returns list shows posted returns only, each read in full, and the query is the number', async () => {
    const backend = new FakeBackend()
      .on('sales_return_search', () => ({
        rows: [
          backendSalesReturnSummary({ id: 9, number: 'RET-0009' }),
          backendSalesReturnSummary({ id: 10, number: null, status: 'DRAFT' }),
        ],
      }))
      .on('sales_return_get', () =>
        backendSalesReturn({ id: 9, status: 'POSTED', number: 'RET-0009' }),
      )
      .on('items_get', () => backendItem({ id: 5, unit: 'PCS' }));

    const res = await bridge(backend).call<unknown, SalesReturn[]>('sales_return_list', {
      query: 'RET-0009',
      from: '2026-12-01',
      to: '2026-12-16',
      limit: 10,
    });

    expect(backend.requestsFor('sales_return_search')).toEqual([
      { number: 'RET-0009', from: '2026-12-01', to: '2026-12-16', limit: 10 },
    ]);
    expect(backend.requestsFor('sales_return_get')).toEqual([{ return_id: 9 }]);
    expect(res.map((r) => r.number)).toEqual(['RET-0009']);
  });
});

describe('day summary and cash-up are wired', () => {
  it('reach the backend (never answered NOT_IMPLEMENTED by the bridge)', async () => {
    const backend = new FakeBackend()
      .on('sales_day_summary', () => {
        throw backendError('FORBIDDEN', 'no summary permission');
      })
      .on('cash_up_create', () => {
        throw backendError('FORBIDDEN', 'no cash-up permission');
      })
      .on('cash_up_post', () => {
        throw backendError('FORBIDDEN', 'no cash-up permission');
      });
    const b = bridge(backend);
    for (const cmd of ['sales_day_summary', 'cash_up_create', 'cash_up_post']) {
      const err = await b.call(cmd, {}).catch((e: unknown) => e);
      expect(err, cmd).toMatchObject({ code: 'FORBIDDEN' });
    }
    expect(backend.sent()).toEqual(['sales_day_summary', 'cash_up_create', 'cash_up_post']);
  });
});

describe('overlapping calls on one invoice draft', () => {
  it('run one after another, so the last draft sent is the one stored and totalled', async () => {
    const order: string[] = [];
    let stored = 0;
    const slowFirst = [30, 0];
    const backend = new FakeBackend()
      .on('sales_invoice_save_draft', (req) => {
        stored = req.lines[0]?.qty ?? 0;
        order.push(`save ${stored}`);
        return savedDraftDetail();
      })
      .on('sales_invoice_validate', () => {
        order.push(`validate ${stored}`);
        return {
          totals: backendSalesTotals({ net_total: stored }),
          warnings: [],
          errors: [],
        };
      });
    const call = backend.call.bind(backend);
    backend.call = async (cmd, req) => {
      if (cmd === 'sales_invoice_save_draft') {
        await new Promise((resolve) => setTimeout(resolve, slowFirst.shift() ?? 0));
      }
      return call(cmd, req);
    };
    const b = bridge(backend);
    const check = (qty: number) =>
      b.call<unknown, { totals: { net_total: number } }>('sales_invoice_validate', {
        draft: draft({ lines: [line({ qty })] }),
      });

    const [first, second] = await Promise.all([check(1000), check(5000)]);

    expect(order).toEqual(['save 1000', 'validate 1000', 'save 5000', 'validate 5000']);
    expect([first.totals.net_total, second.totals.net_total]).toEqual([1000, 5000]);
  });

  it('a refused save does not block the next call', async () => {
    let calls = 0;
    const backend = new FakeBackend()
      .on('sales_invoice_save_draft', () => {
        calls += 1;
        if (calls === 1) throw backendError('VALIDATION', 'Refused');
        return savedDraftDetail();
      })
      .on('sales_invoice_validate', () => ({
        totals: backendSalesTotals(),
        warnings: [],
        errors: [],
      }));
    const b = bridge(backend);
    const first = b.call('sales_invoice_validate', { draft: draft() });
    const second = b.call('sales_invoice_validate', { draft: draft() });

    await expect(first).rejects.toBeInstanceOf(ApiFault);
    await expect(second).resolves.toBeDefined();
  });
});
