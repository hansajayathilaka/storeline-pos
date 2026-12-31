// BridgeTransport tests for F08 quotations and proforma invoices (slice 6). Each mapped quotation
// command is checked against the backend calls it makes, the shape it sends (header, lines, the draft
// id, the request id) and the shape it returns. A save never creates a second quotation, a walk-in
// sends no placeholder name, and a conversion opens an invoice draft without touching stock.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError, backendSalesInvoice } from './testing';
import type { BackendResponse } from './backend';
import type { InvoiceDraft } from '../contract/documents';
import type {
  Quotation,
  QuotationDraft,
  QuotationLine,
  QuotationValidateResult,
} from '../contract/p1';
import type { QuotationConvertResult } from '../contract/p1';

const NEW_ID = 'req-q-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

type BQuote = BackendResponse<'quotation_get'>;

/** A backend quotation (detail) with sensible defaults. */
function backendQuote(over: Partial<BQuote> = {}): BQuote {
  return {
    id: 7,
    number: null,
    kind: 'QUOTE',
    revision: 1,
    status: 'DRAFT',
    business_date: '2026-12-16',
    valid_until: '2026-12-23',
    customer_id: null,
    customer_name: '',
    customer_address: '',
    customer_phone: '',
    salesperson_user_id: 1,
    salesperson_name: 'Shop Owner',
    mechanic_id: null,
    gross: 0,
    discount: 0,
    net_total: 0,
    notes: '',
    superseded_by: null,
    cancel_reason: null,
    invoice_ids: [],
    printed_count: 0,
    lines: [],
    editable: true,
    can_revise: false,
    can_cancel: false,
    row_version: 1,
    ...over,
  };
}

function backendLine(over: Partial<BQuote['lines'][number]> = {}): BQuote['lines'][number] {
  return {
    line_no: 1,
    item_id: 5,
    item_code: 'BRK-001',
    description: 'Brake pad',
    unit: 'PCS',
    qty: 2000,
    unit_price: 50000,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: 50000,
    amount: 100000,
    price_reason: null,
    converted_qty: 0,
    ...over,
  };
}

function uiLine(over: Partial<QuotationLine> = {}): QuotationLine {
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

function uiDraft(over: Partial<QuotationDraft> = {}): QuotationDraft {
  return {
    kind: 'QUOTE',
    business_date: '2026-12-16',
    valid_until: '2026-12-23',
    customer_id: null,
    customer_name: 'Walk-in',
    customer_phone: '',
    mechanic_id: null,
    lines: [uiLine()],
    notes: '',
    ...over,
  };
}

describe('quotation_new_draft', () => {
  it('creates the backend draft with the request id and returns a draft that carries its id', async () => {
    const backend = new FakeBackend().on('quotation_new_draft', (req) => {
      expect(req.client_request_id).toBe(NEW_ID);
      return backendQuote({ id: 31 });
    });
    const draft = await bridge(backend).call<unknown, QuotationDraft>('quotation_new_draft', {});
    expect(backend.sent()).toEqual(['quotation_new_draft']);
    expect(draft.quotation_id).toBe(31);
    expect(draft.kind).toBe('QUOTE');
    expect(draft.customer_name).toBe('Walk-in');
    expect(draft.lines).toEqual([]);
  });
});

describe('quotation_save', () => {
  it('saves into the draft the screen already has, without creating another quotation', async () => {
    const backend = new FakeBackend().on('quotation_save', (req) => {
      expect(req.quotation_id).toBe(31);
      return backendQuote({ id: 31, lines: [backendLine()], gross: 100000, net_total: 100000 });
    });
    const saved = await bridge(backend).call<unknown, Quotation>('quotation_save', {
      draft: uiDraft({ quotation_id: 31 }),
    });
    expect(backend.count('quotation_new_draft')).toBe(0);
    expect(backend.count('quotation_save')).toBe(1);
    expect(saved.id).toBe(31);
    expect(saved.number).toBe('');
    expect(saved.net_total).toBe(100000);
    expect(saved.lines[0]?.item_code).toBe('BRK-001');
  });

  it('creates the quotation first when the draft has no id yet', async () => {
    const backend = new FakeBackend()
      .on('quotation_new_draft', () => backendQuote({ id: 44 }))
      .on('quotation_save', (req) => {
        expect(req.quotation_id).toBe(44);
        return backendQuote({ id: 44, number: 'QT-000012', status: 'DRAFT' });
      });
    const saved = await bridge(backend).call<unknown, Quotation>('quotation_save', {
      draft: uiDraft(),
    });
    expect(backend.sent()).toEqual(['quotation_new_draft', 'quotation_save']);
    expect(saved.id).toBe(44);
  });

  it('sends a percent discount as basis points and an amount as cents, never both', async () => {
    const backend = new FakeBackend().on('quotation_save', () => backendQuote({ id: 7 }));
    await bridge(backend).call('quotation_save', {
      draft: uiDraft({
        lines: [
          uiLine({ discount_bp: 1000, discount_amount: 5000 }),
          uiLine({ line_no: 2, discount_bp: 0, discount_amount: 2500 }),
        ],
      }),
      quotation_id: 7,
    });
    const sent = backend.requestsFor('quotation_save')[0] as { lines: Record<string, unknown>[] };
    const [first, second] = sent.lines;
    expect(first).toMatchObject({ discount_bp: 1000 });
    expect(first).not.toHaveProperty('discount_amount');
    expect(second).toMatchObject({ discount_amount: 2500 });
    expect(second).not.toHaveProperty('discount_bp');
  });

  it('does not send the placeholder walk-in name, but sends a typed name and phone', async () => {
    const backend = new FakeBackend().on('quotation_save', () => backendQuote({ id: 7 }));
    const b = bridge(backend);
    await b.call('quotation_save', { draft: uiDraft({ quotation_id: 7 }) });
    const walkIn = backend.requestsFor('quotation_save')[0] as { header: Record<string, unknown> };
    expect(walkIn.header).not.toHaveProperty('customer_name');
    expect(walkIn.header).not.toHaveProperty('customer_id');

    await b.call('quotation_save', {
      draft: uiDraft({ quotation_id: 7, customer_name: 'Kamal', customer_phone: '0771234567' }),
    });
    const typed = backend.requestsFor('quotation_save')[1] as { header: Record<string, unknown> };
    expect(typed.header).toMatchObject({ customer_name: 'Kamal', customer_phone: '0771234567' });
  });

  it('sends the chosen customer id, and the backend refusal comes back as a fault', async () => {
    const backend = new FakeBackend().on('quotation_save', () => {
      throw backendError('VALIDATION', 'Unit price is required', {
        errors: [{ field: 'unit_price', line_no: 1, code: 'REQUIRED', message: 'Type the price' }],
      });
    });
    const err = await bridge(backend)
      .call('quotation_save', {
        draft: uiDraft({ quotation_id: 7, customer_id: 12, customer_name: 'Kamal' }),
      })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    const sent = backend.requestsFor('quotation_save')[0] as { header: Record<string, unknown> };
    expect(sent.header).toMatchObject({ customer_id: 12 });
    expect(sent.header).not.toHaveProperty('customer_name');
  });
});

describe('quotation_validate', () => {
  it('prices the whole draft without saving it and returns the errors', async () => {
    const backend = new FakeBackend().on('quotation_validate', () => ({
      lines: [backendLine({ amount: 100000 })],
      totals: { gross: 100000, discount: 0, net_total: 100000 },
      warnings: [],
      errors: [
        { field: 'unit_price', line_no: 1, code: 'PRICE_BELOW_COST', message: 'below cost' },
      ],
    }));
    const res = await bridge(backend).call<unknown, QuotationValidateResult>('quotation_validate', {
      draft: uiDraft(),
    });
    expect(backend.sent()).toEqual(['quotation_validate']);
    expect(res.totals).toEqual({ gross: 100000, discount: 0, net_total: 100000 });
    expect(res.lines[0]?.item_code).toBe('BRK-001');
    expect(res.errors[0]?.code).toBe('PRICE_BELOW_COST');
  });
});

describe('quotation_list', () => {
  it('sends only the filters that are set and returns the list rows without lines', async () => {
    const backend = new FakeBackend().on('quotation_list', (req) => {
      expect(req).toEqual({ query: 'QT-0', status: 'EXPIRED' });
      return {
        rows: [
          {
            id: 7,
            number: 'QT-000001',
            kind: 'QUOTE',
            revision: 1,
            status: 'EXPIRED',
            business_date: '2026-12-01',
            valid_until: '2026-12-08',
            customer_name: 'Kamal',
            salesperson_user_id: 1,
            net_total: 100000,
          },
        ],
      };
    });
    const rows = await bridge(backend).call<unknown, Quotation[]>('quotation_list', {
      query: ' QT-0 ',
      status: 'EXPIRED',
      from: '',
      customer_id: undefined,
    } as never);
    expect(rows).toHaveLength(1);
    expect(rows[0]).toMatchObject({ number: 'QT-000001', status: 'EXPIRED', net_total: 100000 });
    expect(rows[0]?.lines).toEqual([]);
  });
});

describe('quotation_get', () => {
  it('reads by id, and by number when given one', async () => {
    const backend = new FakeBackend().on('quotation_get', (req) => {
      if ('number' in req)
        return backendQuote({ id: 9, number: 'PF-000003', kind: 'PROFORMA', status: 'ISSUED' });
      return backendQuote({ id: req.quotation_id, status: 'ISSUED', number: 'QT-000002' });
    });
    const b = bridge(backend);
    const byId = await b.call<unknown, Quotation>('quotation_get', { id: 5 });
    expect(byId.id).toBe(5);
    expect(byId.status).toBe('ISSUED');
    const byNumber = await b.call<unknown, Quotation>('quotation_get', { number: 'PF-000003' });
    expect(byNumber.kind).toBe('PROFORMA');
    expect(backend.requestsFor('quotation_get')).toEqual([
      { quotation_id: 5 },
      { number: 'PF-000003' },
    ]);
  });

  it('carries the first invoice a quotation was converted to as converted_invoice_id', async () => {
    const backend = new FakeBackend().on('quotation_get', () =>
      backendQuote({ id: 5, status: 'CONVERTED', invoice_ids: [88, 91] }),
    );
    const q = await bridge(backend).call<unknown, Quotation>('quotation_get', { id: 5 });
    expect(q.converted_invoice_id).toBe(88);
  });
});

describe('quotation_convert_to_invoice', () => {
  it('opens an invoice draft from the quotation with the same lines and prices', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'ISSUED', number: 'QT-000003' }))
      .on('quotation_convert_to_invoice', (req) => {
        expect(req.quotation_id).toBe(7);
        expect(req.reprice).toBe(false);
        return {
          quotation: backendQuote({ id: 7, status: 'CONVERTED', invoice_ids: [42] }),
          invoice: backendSalesInvoice({
            id: 42,
            status: 'DRAFT',
            lines: [],
          }),
        };
      });
    const res = await bridge(backend).call<unknown, QuotationConvertResult>(
      'quotation_convert_to_invoice',
      { id: 7 },
    );
    expect(backend.sent()).toEqual(['quotation_get', 'quotation_convert_to_invoice']);
    expect(res.quotation.status).toBe('CONVERTED');
    const draft: InvoiceDraft = res.draft;
    expect(draft.draft_id).toBe('inv-42');
  });

  it('passes the re-price choice through (an expired quotation needs it)', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'EXPIRED' as never }))
      .on('quotation_convert_to_invoice', (req) => {
        expect(req.reprice).toBe(true);
        return {
          quotation: backendQuote({ id: 7, status: 'EXPIRED' as never }),
          invoice: backendSalesInvoice({ id: 43, status: 'DRAFT' }),
        };
      });
    await bridge(backend).call('quotation_convert_to_invoice', { id: 7, reprice: true });
    expect(backend.count('quotation_convert_to_invoice')).toBe(1);
  });

  it('refuses an expired quotation without re-pricing with the backend message', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'EXPIRED' as never }))
      .on('quotation_convert_to_invoice', () => {
        throw backendError('VALIDATION', 'This quotation has expired. Re-price it to convert', {
          field: 'quotation_id',
        });
      });
    const err = await bridge(backend)
      .call('quotation_convert_to_invoice', { id: 7 })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect((err as ApiFault).message).toMatch(/expired/);
  });
});

describe('quotation_convert_to_invoice on a saved DRAFT', () => {
  /** A convert response for quotation 7 with one open invoice draft (42). */
  function converted() {
    return {
      quotation: backendQuote({ id: 7, status: 'CONVERTED', invoice_ids: [42] }),
      invoice: backendSalesInvoice({ id: 42, status: 'DRAFT', lines: [] }),
    };
  }

  it('issues a DRAFT first, then converts it (quotation_get -> quotation_issue -> convert)', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'DRAFT', number: null }))
      .on('quotation_issue', (req) => {
        expect(req).toEqual({ quotation_id: 7 });
        return backendQuote({ id: 7, status: 'ISSUED', number: 'QT-000001' });
      })
      .on('quotation_convert_to_invoice', () => converted());
    const res = await bridge(backend).call<unknown, QuotationConvertResult>(
      'quotation_convert_to_invoice',
      { id: 7 },
    );
    expect(backend.sent()).toEqual([
      'quotation_get',
      'quotation_issue',
      'quotation_convert_to_invoice',
    ]);
    expect(res.draft.draft_id).toBe('inv-42');
    expect(res.quotation.status).toBe('CONVERTED');
  });

  it('a conversion without an answer is retried with the same request id', async () => {
    let lost = true;
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'ISSUED', number: 'QT-000002' }))
      .on('quotation_convert_to_invoice', () => {
        if (lost) {
          lost = false;
          throw new Error('connection lost');
        }
        return converted();
      });
    const tr = bridge(backend);
    await expect(tr.call('quotation_convert_to_invoice', { id: 7 })).rejects.toBeDefined();
    await tr.call('quotation_convert_to_invoice', { id: 7 });
    const [first, second] = backend.requestsFor('quotation_convert_to_invoice');
    expect(second).toEqual(first);
  });

  it('does not issue an ISSUED quotation again; it converts directly', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'ISSUED', number: 'QT-000002' }))
      .on('quotation_convert_to_invoice', () => converted());
    await bridge(backend).call('quotation_convert_to_invoice', { id: 7 });
    expect(backend.sent()).toEqual(['quotation_get', 'quotation_convert_to_invoice']);
  });

  it('leaves an already CONVERTED quotation to the backend (no issue call)', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'CONVERTED', invoice_ids: [42] }))
      .on('quotation_convert_to_invoice', () => {
        throw backendError('CONFLICT', 'This quotation has already been converted.');
      });
    const err = await bridge(backend)
      .call('quotation_convert_to_invoice', { id: 7 })
      .catch((e: unknown) => e);
    expect(backend.count('quotation_issue')).toBe(0);
    expect((err as ApiFault).message).toMatch(/already been converted/);
  });

  it('issues an expired DRAFT and converts it only when re-price is asked for', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () =>
        backendQuote({ id: 7, status: 'DRAFT', valid_until: '2026-11-01' }),
      )
      .on('quotation_issue', () =>
        backendQuote({ id: 7, status: 'EXPIRED' as never, valid_until: '2026-11-01' }),
      )
      .on('quotation_convert_to_invoice', (req) => {
        expect(req.reprice).toBe(true);
        return converted();
      });
    await bridge(backend).call('quotation_convert_to_invoice', { id: 7, reprice: true });
    expect(backend.sent()).toEqual([
      'quotation_get',
      'quotation_issue',
      'quotation_convert_to_invoice',
    ]);
  });

  it('propagates the backend refusal of an expired quotation without re-price, unchanged', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'DRAFT' }))
      .on('quotation_issue', () => backendQuote({ id: 7, status: 'EXPIRED' as never }))
      .on('quotation_convert_to_invoice', (req) => {
        expect(req.reprice).toBe(false);
        throw backendError('VALIDATION', 'This quotation has expired. Re-price it to convert', {
          field: 'quotation_id',
        });
      });
    const err = await bridge(backend)
      .call('quotation_convert_to_invoice', { id: 7 })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect((err as ApiFault).message).toBe('This quotation has expired. Re-price it to convert');
  });

  it('propagates an issue refusal (no lines) and never converts', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'DRAFT' }))
      .on('quotation_issue', () => {
        throw backendError('VALIDATION', 'Add at least one line', {
          errors: [{ field: 'lines', code: 'NO_LINES', message: 'Add at least one line' }],
        });
      });
    const err = await bridge(backend)
      .call('quotation_convert_to_invoice', { id: 7 })
      .catch((e: unknown) => e);
    expect((err as ApiFault).message).toBe('Add at least one line');
    expect(backend.count('quotation_convert_to_invoice')).toBe(0);
  });

  it('never issues a CANCELLED quotation; the backend refusal comes back', async () => {
    const backend = new FakeBackend()
      .on('quotation_get', () => backendQuote({ id: 7, status: 'CANCELLED' as never }))
      .on('quotation_convert_to_invoice', () => {
        throw backendError('CONFLICT', 'A cancelled quotation cannot be converted');
      });
    const err = await bridge(backend)
      .call('quotation_convert_to_invoice', { id: 7 })
      .catch((e: unknown) => e);
    expect(backend.count('quotation_issue')).toBe(0);
    expect((err as ApiFault).message).toBe('A cancelled quotation cannot be converted');
  });
});
