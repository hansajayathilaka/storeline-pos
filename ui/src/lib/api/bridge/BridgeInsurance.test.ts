// BridgeTransport tests for F09 insurance claim bills. The bill is a claim document: the backend numbers
// it on issue, answers the totals on every save, and the header a chosen customer supplies replaces the
// typed claimant fields. These tests pin what is sent, what comes back, and which actions the bill allows.
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError } from './testing';
import type { BackendResponse } from './backend';
import type {
  InsuranceBill,
  InsuranceBillSummary,
  InsurancePrintResult,
  InsuranceBillHeader,
} from '../contract/insurance';

const NEW_ID = 'req-i-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

type BBill = BackendResponse<'insurance_bill_get'>;

function backendBill(over: Partial<BBill> = {}): BBill {
  return {
    id: 3,
    number: null,
    revision: 1,
    status: 'DRAFT',
    business_date: '2026-12-16',
    customer_id: null,
    claimant_name: 'Nimal Perera',
    claimant_address: 'Kandy',
    claimant_phone: '0771234567',
    insurer_name: 'Sri Insurance',
    policy_no: 'P-1',
    claim_no: 'C-9',
    vehicle_no: 'WP ABC-1234',
    vehicle_model: 'Bajaj RE',
    salesperson_user_id: 2,
    salesperson_name: 'Sales One',
    gross: 120000,
    discount: 0,
    net_total: 120000,
    notes: '',
    superseded_by: null,
    cancel_reason: null,
    invoice_ids: [],
    printed_count: 0,
    lines: [
      {
        line_no: 1,
        item_id: 7,
        item_code: 'BR-001',
        description: 'Brake shoe',
        unit: 'PCS',
        qty: 2000,
        unit_price: 60000,
        discount_bp: 0,
        discount_amount: 0,
        net_unit_price: 60000,
        amount: 120000,
        price_reason: null,
        converted_qty: 0,
      },
    ],
    editable: true,
    can_revise: false,
    can_cancel: false,
    row_version: 1,
    ...over,
  };
}

describe('insurance claim bills (F09-FR-001..006)', () => {
  it('a bill with a chosen customer does not send the typed claimant fields', async () => {
    const backend = new FakeBackend().on('insurance_bill_create', () =>
      backendBill({ customer_id: 4 }),
    );
    const header: InsuranceBillHeader = {
      business_date: '2026-12-16',
      customer_id: 4,
      claimant_name: 'Typed name',
      claimant_address: 'Typed address',
      claimant_phone: '',
      insurer_name: ' Sri Insurance ',
      policy_no: '',
      claim_no: 'C-9',
      vehicle_no: '',
      vehicle_model: '',
      notes: '',
    };

    const bill = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_create', {
      client_request_id: 'ins-1',
      header,
      lines: [{ item_id: 7, qty: 2000, unit_price: 60000 }],
    });

    expect(backend.requestsFor('insurance_bill_create')).toEqual([
      {
        client_request_id: 'ins-1',
        header: {
          business_date: '2026-12-16',
          customer_id: 4,
          insurer_name: 'Sri Insurance',
          claim_no: 'C-9',
        },
        lines: [{ item_id: 7, qty: 2000, unit_price: 60000 }],
      },
    ]);
    expect(bill).toMatchObject({ id: 3, status: 'DRAFT', number: null, net_total: 120000 });
    expect(bill.lines[0]).toMatchObject({ item_code: 'BR-001', qty: 2000, unit_price: 60000 });
  });

  it('a typed claimant is sent when there is no customer, and blank fields are left out', async () => {
    const backend = new FakeBackend().on('insurance_bill_create', () => backendBill());

    await bridge(backend).call('insurance_bill_create', {
      client_request_id: 'ins-2',
      header: {
        business_date: '2026-12-16',
        customer_id: null,
        claimant_name: ' Nimal Perera ',
        claimant_address: '',
        claimant_phone: '0771234567',
        insurer_name: '',
        policy_no: '',
        claim_no: '',
        vehicle_no: '',
        vehicle_model: '',
        notes: '',
      },
      lines: [{ description: 'Labour', qty: 1000, unit_price: 500000 }],
    });

    expect(backend.requestsFor('insurance_bill_create')[0]).toEqual({
      client_request_id: 'ins-2',
      header: {
        business_date: '2026-12-16',
        claimant_name: 'Nimal Perera',
        claimant_phone: '0771234567',
      },
      lines: [{ description: 'Labour', qty: 1000, unit_price: 500000 }],
    });
  });

  it('an update replaces the header and lines of a draft by bill id', async () => {
    const backend = new FakeBackend().on('insurance_bill_update', () =>
      backendBill({ row_version: 2 }),
    );

    const bill = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_update', {
      bill_id: 3,
      header: {
        business_date: '2026-12-16',
        customer_id: null,
        claimant_name: 'Nimal',
        claimant_address: '',
        claimant_phone: '',
        insurer_name: '',
        policy_no: '',
        claim_no: '',
        vehicle_no: '',
        vehicle_model: '',
        notes: '',
      },
      lines: [{ item_id: 7, qty: 1000 }],
    });

    expect(backend.requestsFor('insurance_bill_update')).toEqual([
      {
        bill_id: 3,
        header: { business_date: '2026-12-16', claimant_name: 'Nimal' },
        lines: [{ item_id: 7, qty: 1000 }],
      },
    ]);
    expect(bill.row_version).toBe(2);
  });

  it('issue numbers the bill and returns it; revise and get pass only the bill id', async () => {
    const backend = new FakeBackend()
      .on('insurance_bill_issue', () =>
        backendBill({ status: 'ISSUED', number: 'INS-000001', editable: false, can_cancel: true }),
      )
      .on('insurance_bill_revise', () =>
        backendBill({ id: 8, revision: 2, status: 'DRAFT', number: null }),
      )
      .on('insurance_bill_get', () => backendBill({ status: 'ISSUED', number: 'INS-000001' }));

    const issued = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_issue', {
      bill_id: 3,
    });
    const revised = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_revise', {
      bill_id: 3,
    });
    const got = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_get', {
      bill_id: 3,
    });

    expect(backend.requestsFor('insurance_bill_issue')).toEqual([{ bill_id: 3 }]);
    expect(backend.requestsFor('insurance_bill_revise')).toEqual([{ bill_id: 3 }]);
    expect(backend.requestsFor('insurance_bill_get')).toEqual([{ bill_id: 3 }]);
    expect(issued).toMatchObject({ status: 'ISSUED', number: 'INS-000001', editable: false });
    expect(revised).toMatchObject({ id: 8, revision: 2, status: 'DRAFT' });
    expect(got.number).toBe('INS-000001');
  });

  it('cancel sends the reason with the bill id and returns the cancelled bill', async () => {
    const backend = new FakeBackend().on('insurance_bill_cancel', () =>
      backendBill({
        status: 'CANCELLED',
        number: 'INS-000001',
        cancel_reason: 'Wrong claim',
        can_cancel: false,
      }),
    );

    const bill = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_cancel', {
      bill_id: 3,
      reason: ' Wrong claim ',
    });

    expect(backend.requestsFor('insurance_bill_cancel')).toEqual([
      { bill_id: 3, reason: ' Wrong claim ' },
    ]);
    expect(bill).toMatchObject({ status: 'CANCELLED', cancel_reason: 'Wrong claim' });
  });

  it('search sends only the filters that are set and maps each row to the summary', async () => {
    const row: BackendResponse<'insurance_bill_search'>['rows'][number] = {
      id: 3,
      number: 'INS-000001',
      revision: 1,
      status: 'ISSUED',
      business_date: '2026-12-16',
      claimant_name: 'Nimal Perera',
      insurer_name: 'Sri Insurance',
      claim_no: 'C-9',
      salesperson_user_id: 2,
      net_total: 120000,
    };
    const backend = new FakeBackend().on('insurance_bill_search', () => ({ rows: [row] }));

    const rows = await bridge(backend).call<unknown, InsuranceBillSummary[]>(
      'insurance_bill_search',
      {
        query: '  INS-',
        insurer_name: '',
        status: 'ISSUED',
        from: '2026-12-01',
        to: '2026-12-31',
      },
    );

    expect(backend.requestsFor('insurance_bill_search')).toEqual([
      { query: 'INS-', status: 'ISSUED', from: '2026-12-01', to: '2026-12-31' },
    ]);
    expect(rows).toEqual([
      {
        id: 3,
        number: 'INS-000001',
        revision: 1,
        status: 'ISSUED',
        business_date: '2026-12-16',
        claimant_name: 'Nimal Perera',
        insurer_name: 'Sri Insurance',
        claim_no: 'C-9',
        salesperson_user_id: 2,
        net_total: 120000,
      },
    ]);
  });

  it('print returns the printable text and the copy number, and the count is the backend count', async () => {
    const backend = new FakeBackend().on('insurance_bill_print', () => ({
      content: 'INSURANCE CLAIM INS-000001\nTotal 1,200.00',
      copy_no: 2,
    }));

    const res = await bridge(backend).call<unknown, InsurancePrintResult>('insurance_bill_print', {
      bill_id: 3,
    });

    expect(backend.requestsFor('insurance_bill_print')).toEqual([{ bill_id: 3 }]);
    expect(res).toEqual({ content: 'INSURANCE CLAIM INS-000001\nTotal 1,200.00', copy_no: 2 });
  });

  it('a bill made from a sales invoice sends the invoice id with the request id', async () => {
    const backend = new FakeBackend().on('insurance_bill_from_invoice', () =>
      backendBill({ customer_id: 4, invoice_ids: [12] }),
    );

    const bill = await bridge(backend).call<unknown, InsuranceBill>('insurance_bill_from_invoice', {
      client_request_id: 'from-12',
      invoice_id: 12,
    });

    expect(backend.requestsFor('insurance_bill_from_invoice')).toEqual([
      { client_request_id: 'from-12', invoice_id: 12 },
    ]);
    expect(bill.invoice_ids).toEqual([12]);
  });

  it('a refused issue reaches the screen as the backend error, not a success', async () => {
    const backend = new FakeBackend().on('insurance_bill_issue', () => {
      throw backendError('CONFLICT', 'The bill is already issued.');
    });

    const err = await bridge(backend)
      .call('insurance_bill_issue', { bill_id: 3 })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'CONFLICT', message: 'The bill is already issued.' });
  });
});
