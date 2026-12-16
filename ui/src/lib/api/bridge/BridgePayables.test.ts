// BridgeTransport tests for F12 supplier payables (slice 4): the supplier card's open items, ledger,
// overdue money and last GRN, and the supplier ledger command, all read from the backend payables.
import { describe, expect, it } from 'vitest';
import type { ApEntry, SupplierCard } from '../contract/payables';
import { BridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendError,
  backendGrnSummary,
  backendSupplier,
  backendSupplierCard,
} from './testing';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-new');
}

const OPEN_ITEM = {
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
  status: 'PART_PAID',
};

const LEDGER = {
  supplier_id: 3,
  supplier_name: 'Lanka Parts',
  lines: [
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
  ],
  balance: 17000,
};

function payablesBackend(): FakeBackend {
  return new FakeBackend()
    .on('ap_ledger', () => LEDGER)
    .on('ap_open_items', () => ({ items: [OPEN_ITEM], total: 27000 }))
    .on('ap_ageing', () => ({
      as_of: '2026-12-16',
      rows: [
        {
          supplier_id: 3,
          supplier_name: 'Lanka Parts',
          buckets: [0, 27000, 0, 0, 0],
          total: 27000,
        },
      ],
      totals: [0, 27000, 0, 0, 0],
      total: 27000,
    }))
    .on('grn_search', () => ({ rows: [backendGrnSummary({ id: 7, number: 'GRN-2026-0007' })] }));
}

describe('ap_ledger', () => {
  it('reads the backend ledger and the posted GRNs, and maps each line to a credit or a debit with its balance', async () => {
    const backend = payablesBackend();
    const entries = await bridge(backend).call<unknown, ApEntry[]>('ap_ledger', { supplier_id: 3 });

    expect(backend.requestsFor('ap_ledger')).toEqual([{ supplier_id: 3 }]);
    expect(backend.requestsFor('grn_search')).toEqual([
      { supplier_id: 3, status: 'POSTED', limit: 500 },
    ]);
    expect(entries.map((e) => [e.doc_no, e.debit, e.credit, e.running_balance, e.doc_id])).toEqual([
      ['GRN-2026-0007', 0, 27000, 27000, 7],
      ['SPV-1', 10000, 0, 17000, null],
    ]);
  });

  it('the date range (inclusive) filters the lines; each balance still runs from the start of the ledger', async () => {
    const entries = await bridge(payablesBackend()).call<unknown, ApEntry[]>('ap_ledger', {
      supplier_id: 3,
      from: '2026-11-22',
      to: '2026-11-30',
    });
    expect(entries).toHaveLength(1);
    expect(entries[0]).toMatchObject({ doc_no: 'SPV-1', running_balance: 17000 });
  });

  it('a backend refusal reaches the screen with its code and message', async () => {
    const backend = new FakeBackend()
      .on('ap_ledger', () => {
        throw backendError('NOT_FOUND', 'Supplier 99 not found');
      })
      .on('grn_search', () => ({ rows: [] }));
    const err = await bridge(backend)
      .call('ap_ledger', { supplier_id: 99 })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_FOUND', message: 'Supplier 99 not found' });
  });
});

describe('suppliers_card with the payables', () => {
  it('fills the open items, ledger, overdue total and last GRN from the backend reads', async () => {
    const backend = payablesBackend().on('suppliers_card', () =>
      backendSupplierCard({
        supplier: backendSupplier({ id: 3, name: 'Lanka Parts' }),
        balance: 17000,
      }),
    );

    const card = await bridge(backend).call<unknown, SupplierCard>('suppliers_card', { id: 3 });

    expect(backend.requestsFor('ap_open_items')).toEqual([{ supplier_id: 3 }]);
    expect(backend.requestsFor('ap_ageing')).toEqual([{}]);
    expect(card.open_total).toBe(17000);
    expect(card.overdue_total).toBe(27000);
    expect(card.open_items[0]).toMatchObject({
      doc_no: 'GRN-2026-0007',
      doc_id: 7,
      status: 'PARTLY_PAID',
      overdue_days: 15,
    });
    expect(card.ledger).toHaveLength(2);
    expect(card.last_grn).toMatchObject({ id: 7, number: 'GRN-2026-0007' });
    // No backend read yet for these two: they stay empty.
    expect(card.last_payment).toBeNull();
    expect(card.items_supplied).toEqual([]);
  });

  it('a supplier with nothing owed has no overdue money and no open rows', async () => {
    const backend = new FakeBackend()
      .on('suppliers_card', () =>
        backendSupplierCard({ supplier: backendSupplier({ id: 4 }), balance: 0 }),
      )
      .on('ap_open_items', () => ({ items: [], total: 0 }))
      .on('ap_ledger', () => ({ supplier_id: 4, supplier_name: 'Other', lines: [], balance: 0 }))
      .on('ap_ageing', () => ({ as_of: '2026-12-16', rows: [], totals: [0, 0, 0, 0, 0], total: 0 }))
      .on('grn_search', () => ({ rows: [] }));
    const card = await bridge(backend).call<unknown, SupplierCard>('suppliers_card', { id: 4 });
    expect(card).toMatchObject({ overdue_total: 0, open_items: [], ledger: [], last_grn: null });
  });
});
