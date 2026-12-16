// Pure translations for F12 supplier payables: status names, the overdue derivation, the supplier
// ledger (debit and credit from the signed amount, the date range), open items and the last GRN.
import { describe, expect, it } from 'vitest';
import type { ApItem } from '../generated/ApItem';
import type { ApLedgerResponse } from '../generated/ApLedgerResponse';
import type { ApAgeingRow } from '../generated/ApAgeingRow';
import type { GrnSummary } from '../generated/GrnSummary';
import { ApiFault } from '../transport';
import {
  apLedgerFromBackend,
  apOpenItemFromBackend,
  apStatusFromBackend,
  daysBetween,
  grnIdsByNumber,
  lastGrnFromBackend,
  overdueTotal,
  supplierCardPayables,
} from './translate-payables';
import { backendGrnSummary } from './testing';

function apItem(over: Partial<ApItem> = {}): ApItem {
  return {
    entry_id: 11,
    supplier_id: 3,
    supplier_name: 'Lanka Parts',
    business_date: '2026-11-20',
    due_date: '2026-12-01',
    doc_type: 'GRN',
    doc_no: 'GRN-2026-0007',
    supplier_invoice_no: 'SI-778',
    amount: 27000,
    open_amount: 27000,
    status: 'OPEN',
    ...over,
  };
}

function ledger(lines: ApLedgerResponse['lines'], balance: number): ApLedgerResponse {
  return { supplier_id: 3, supplier_name: 'Lanka Parts', lines, balance };
}

describe('daysBetween and status names', () => {
  it('counts whole days between two business dates (negative when the second is earlier)', () => {
    expect(daysBetween('2026-12-01', '2026-12-16')).toBe(15);
    expect(daysBetween('2026-12-16', '2026-12-01')).toBe(-15);
    expect(daysBetween('2026-02-28', '2026-03-01')).toBe(1);
  });

  it('maps the backend status names; PART_PAID is shown as PARTLY_PAID', () => {
    expect(apStatusFromBackend('OPEN')).toBe('OPEN');
    expect(apStatusFromBackend('PART_PAID')).toBe('PARTLY_PAID');
    expect(apStatusFromBackend('SETTLED')).toBe('SETTLED');
  });

  it('an unknown status is refused as INTERNAL rather than shown', () => {
    expect(() => apStatusFromBackend('WRITTEN_OFF')).toThrow(ApiFault);
  });
});

describe('overdueTotal', () => {
  it('is the owed amount past its due date: every ageing bucket but "not due"', () => {
    const row: ApAgeingRow = {
      supplier_id: 3,
      supplier_name: 'Lanka Parts',
      buckets: [4000, 6000, 0, 500, 0],
      total: 10500,
    };
    expect(overdueTotal(row)).toBe(6500);
  });

  it('a supplier with nothing owed has no overdue money', () => {
    expect(overdueTotal(undefined)).toBe(0);
  });
});

describe('grnIdsByNumber and lastGrnFromBackend', () => {
  it('maps each posted GRN number to its id, and skips a GRN without a number', () => {
    const rows: GrnSummary[] = [
      backendGrnSummary({ id: 12, number: 'GRN-2026-0012' }),
      backendGrnSummary({ id: 13, number: null, status: 'DRAFT' }),
    ];
    expect([...grnIdsByNumber(rows)]).toEqual([['GRN-2026-0012', 12]]);
  });

  it('the last GRN is the first listed (the backend lists newest first), or null with none', () => {
    const rows = [
      backendGrnSummary({ id: 12, number: 'GRN-2026-0012', grand_total: 9000 }),
      backendGrnSummary({ id: 7, number: 'GRN-2026-0007' }),
    ];
    expect(lastGrnFromBackend(rows)).toEqual({
      id: 12,
      number: 'GRN-2026-0012',
      business_date: '2026-12-16',
      grand_total: 9000,
    });
    expect(lastGrnFromBackend([])).toBeNull();
  });
});

describe('apOpenItemFromBackend', () => {
  it('links a GRN row to its GRN id, and computes the days past due at the ageing date', () => {
    const out = apOpenItemFromBackend(apItem(), {
      asOf: '2026-12-16',
      docIds: new Map([['GRN-2026-0007', 7]]),
    });
    expect(out).toEqual({
      id: 11,
      supplier_id: 3,
      doc_type: 'GRN',
      doc_id: 7,
      doc_no: 'GRN-2026-0007',
      supplier_invoice_no: 'SI-778',
      doc_date: '2026-11-20',
      due_date: '2026-12-01',
      original_amount: 27000,
      open_amount: 27000,
      status: 'OPEN',
      overdue_days: 15,
    });
  });

  it('a row that is not due yet is 0 days overdue; a missing due date takes the document date', () => {
    const notDue = apOpenItemFromBackend(apItem({ due_date: '2026-12-31' }), {
      asOf: '2026-12-16',
      docIds: new Map(),
    });
    expect(notDue).toMatchObject({ overdue_days: 0, due_date: '2026-12-31' });

    const noDue = apOpenItemFromBackend(
      apItem({ due_date: undefined, supplier_invoice_no: undefined }),
      {
        asOf: '2026-12-16',
        docIds: new Map(),
      },
    );
    expect(noDue).toMatchObject({
      due_date: '2026-11-20',
      overdue_days: 26,
      supplier_invoice_no: '',
    });
  });

  it('a GRN the supplier list does not show is not linked, and a payment row has no document id', () => {
    const unlinked = apOpenItemFromBackend(apItem(), { asOf: '2026-12-16', docIds: new Map() });
    expect(unlinked.doc_id).toBeNull();
    const payment = apOpenItemFromBackend(
      apItem({ doc_type: 'SUPPLIER_PAYMENT', doc_no: 'SPV-1', amount: -500, open_amount: -500 }),
      { asOf: '2026-12-16', docIds: new Map([['SPV-1', 99]]) },
    );
    expect(payment.doc_id).toBeNull();
  });
});

describe('apLedgerFromBackend', () => {
  const lines = [
    {
      business_date: '2026-11-20',
      doc_type: 'GRN',
      doc_no: 'GRN-2026-0007',
      amount: 27000,
      balance: 27000,
    },
    {
      business_date: '2026-11-25',
      doc_type: 'SUPPLIER_PAYMENT',
      doc_no: 'SPV-1',
      amount: -10000,
      balance: 17000,
    },
    {
      business_date: '2026-12-02',
      doc_type: 'GRN',
      doc_no: 'GRN-2026-0009',
      amount: 5000,
      balance: 22000,
    },
  ];

  it('a positive line is a credit (owed to the supplier), a negative one a debit; the balance is the backend running balance', () => {
    const out = apLedgerFromBackend(ledger(lines, 22000), {
      docIds: new Map([['GRN-2026-0007', 7]]),
    });
    expect(out).toEqual([
      {
        id: 1,
        supplier_id: 3,
        business_date: '2026-11-20',
        doc_type: 'GRN',
        doc_id: 7,
        doc_no: 'GRN-2026-0007',
        description: '',
        debit: 0,
        credit: 27000,
        running_balance: 27000,
      },
      {
        id: 2,
        supplier_id: 3,
        business_date: '2026-11-25',
        doc_type: 'SUPPLIER_PAYMENT',
        doc_id: null,
        doc_no: 'SPV-1',
        description: '',
        debit: 10000,
        credit: 0,
        running_balance: 17000,
      },
      expect.objectContaining({ id: 3, doc_id: null, credit: 5000, running_balance: 22000 }),
    ]);
  });

  it('the date range filters the lines after the balances are read, so each balance still runs from the start', () => {
    const out = apLedgerFromBackend(ledger(lines, 22000), {
      docIds: new Map(),
      from: '2026-11-22',
      to: '2026-11-30',
    });
    expect(out.map((e) => e.doc_no)).toEqual(['SPV-1']);
    expect(out[0]).toMatchObject({ id: 2, running_balance: 17000 });
  });
});

describe('supplierCardPayables', () => {
  it('joins the open items, the ledger, the overdue money and the last GRN, and leaves the last payment and items supplied out', () => {
    const out = supplierCardPayables({
      asOf: '2026-12-16',
      openItems: [apItem()],
      ledger: ledger(
        [
          {
            business_date: '2026-11-20',
            doc_type: 'GRN',
            doc_no: 'GRN-2026-0007',
            amount: 27000,
            balance: 27000,
          },
        ],
        27000,
      ),
      ageingRow: {
        supplier_id: 3,
        supplier_name: 'Lanka Parts',
        buckets: [0, 27000, 0, 0, 0],
        total: 27000,
      },
      grns: [backendGrnSummary({ id: 7, number: 'GRN-2026-0007' })],
    });
    expect(out.overdue_total).toBe(27000);
    expect(out.open_items[0]).toMatchObject({ doc_id: 7, overdue_days: 15 });
    expect(out.ledger[0]).toMatchObject({ doc_id: 7, credit: 27000 });
    expect(out.last_grn).toMatchObject({ id: 7, number: 'GRN-2026-0007' });
  });
});
