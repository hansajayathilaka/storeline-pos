// BridgeTransport tests for F10 receipts and receivables and F11 cheques (slice 3). Receipts are
// auto-allocated and warnings are never acknowledged by the bridge. A cheque action maps to the
// backend command it names; deposit and return are refused (they need fields the screen lacks).
import { describe, expect, it } from 'vitest';
import { BridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendAgeingRow,
  backendArItem,
  backendCustomer,
  backendError,
  backendLedgerLine,
  backendRef,
  backendChequeDetail,
  backendChequeRow,
  backendReceipt,
  backendReceiptAllocation,
  backendWarning,
} from './testing';
import type {
  ArAgeingResult,
  ArEntry,
  ArOpenItem,
  ReceiptValidateResult,
  ReceiptPostResult,
} from '../contract/receivables';
import type { BankAccount, Cheque } from '../contract/p1';
import type { BankDepositDetail, BankDepositRow } from '../generated';

const NEW_ID = 'req-new';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

function withBanks(backend: FakeBackend): FakeBackend {
  return backend.on('refdata_list', (req) => ({
    entries:
      req.kind === 'BANK' ? [backendRef({ kind: 'BANK', id: 2, name: 'Bank of Ceylon' })] : [],
  }));
}

/** A customer record as the backend answers `customers_get`. */
function customer() {
  return backendCustomer({ id: 11, name: 'Nimal Fernando' });
}

describe('receipt_validate', () => {
  it('sends the amount as one cash tender, auto-allocated, and reads the allocation preview, open total and name', async () => {
    const backend = new FakeBackend()
      .on('customers_get', () => customer())
      .on('ar_open_items', () => ({
        customer_id: 11,
        as_of: '2026-12-16',
        items: [backendArItem()],
        balance: 50000,
      }))
      .on('receipt_validate', () => ({
        tender_total: 50000,
        allocated_total: 50000,
        settlement_discount: 0,
        advance_amount: 0,
        allocations: [backendReceiptAllocation({ amount: 50000 })],
        warnings: [],
        errors: [],
      }));

    const res = await bridge(backend).call<unknown, ReceiptValidateResult>('receipt_validate', {
      customer_id: 11,
      amount: 50000,
    });

    expect(backend.requestsFor('receipt_validate')).toEqual([
      {
        client_request_id: NEW_ID,
        customer_id: 11,
        tenders: [{ kind: 'CASH', amount: 50000 }],
        allocations: [],
        auto_allocate: true,
        acknowledged_warnings: [],
      },
    ]);
    expect(res).toEqual({
      customer_id: 11,
      customer_name: 'Nimal Fernando',
      open_total: 50000,
      allocations: [
        {
          open_item_id: 71,
          doc_no: 'INV-0042',
          doc_date: '2026-12-01',
          due_date: '2026-12-31',
          original_amount: 100000,
          open_amount: 100000,
          proposed: 50000,
        },
      ],
      advance_amount: 0,
      warnings: [],
      errors: [],
    });
  });

  it('an advance and the warnings and errors the backend reports come through', async () => {
    const warning = backendWarning({
      code: 'CREDIT_LIMIT',
      key: 'CREDIT_LIMIT:11',
      message: 'Over the limit',
    });
    const backend = new FakeBackend()
      .on('customers_get', () => customer())
      .on('ar_open_items', () => ({ customer_id: 11, as_of: '2026-12-16', items: [], balance: 0 }))
      .on('receipt_validate', () => ({
        tender_total: 20000,
        allocated_total: 0,
        settlement_discount: 0,
        advance_amount: 20000,
        allocations: [],
        warnings: [warning],
        errors: [{ field: 'amount', code: 'ZERO', message: 'Amount is zero' }],
      }));

    const res = await bridge(backend).call<unknown, ReceiptValidateResult>('receipt_validate', {
      customer_id: 11,
      amount: 20000,
    });

    expect(res).toMatchObject({
      advance_amount: 20000,
      warnings: [warning],
      errors: [{ code: 'ZERO' }],
    });
  });
});

describe('receipt_post', () => {
  it('posts a cheque and a cash tender, the cheque bank resolved to its id; the receipt and the customer are read back', async () => {
    const backend = withBanks(new FakeBackend())
      .on('receipt_post', () => ({
        receipt: backendReceipt({
          tenders: [
            {
              kind: 'CASH',
              amount: 30000,
              reference: null,
              cheque_id: null,
              cheque_no: null,
              cheque_date: null,
              cheque_status: null,
            },
          ],
        }),
        journal_number: 'JV-0007',
        warnings: [],
      }))
      .on('customers_get', () => customer());

    const res = await bridge(backend).call<unknown, ReceiptPostResult>('receipt_post', {
      customer_id: 11,
      business_date: '2026-12-16',
      tenders: [
        { kind: 'CASH', amount: 30000 },
        {
          kind: 'CHEQUE',
          amount: 20000,
          reference: 'Cheque from Nimal',
          cheque: {
            bank: 'Bank of Ceylon',
            branch: 'Kandy',
            cheque_no: '004512',
            cheque_date: '2026-12-20',
          },
        },
      ],
      note: 'Part payment',
      client_request_id: 'rcp-1',
    });

    expect(backend.requestsFor('receipt_post')).toEqual([
      {
        client_request_id: 'rcp-1',
        customer_id: 11,
        business_date: '2026-12-16',
        tenders: [
          { kind: 'CASH', amount: 30000 },
          {
            kind: 'CHEQUE',
            amount: 20000,
            reference: 'Cheque from Nimal',
            cheque: { bank_id: 2, branch: 'Kandy', cheque_no: '004512', cheque_date: '2026-12-20' },
          },
        ],
        allocations: [],
        auto_allocate: true,
        acknowledged_warnings: [],
        notes: 'Part payment',
      },
    ]);
    expect(res.receipt).toMatchObject({
      number: 'RCP-0003',
      total: 50000,
      applied_amount: 50000,
      customer_name: 'Nimal Fernando',
    });
    expect(res.customer.name).toBe('Nimal Fernando');
    expect(backend.requestsFor('customers_get')).toEqual([{ id: 11 }]);
  });

  it('a warning the backend refuses comes back with its keys; the confirmed keys are then sent and the receipt posts', async () => {
    const warning = backendWarning({
      code: 'CREDIT_LIMIT',
      key: 'CREDIT_LIMIT:11',
      message: 'Over the limit',
    });
    const backend = new FakeBackend()
      .on('customers_get', () => customer())
      .on('receipt_post', (req) => {
        if (req.acknowledged_warnings.length === 0) {
          throw backendError('VALIDATION', 'Please acknowledge the warnings', {
            warnings: [warning],
          });
        }
        return { receipt: backendReceipt(), journal_number: 'JV-1', warnings: [warning] };
      });
    const b = bridge(backend);
    const input = {
      customer_id: 11,
      tenders: [{ kind: 'CASH' as const, amount: 50000 }],
      client_request_id: 'rcp-1',
    };

    const refused = await b.call('receipt_post', input).catch((e: unknown) => e);
    expect(refused).toMatchObject({ code: 'VALIDATION', details: { warnings: [warning] } });

    const posted = await b.call<unknown, ReceiptPostResult>('receipt_post', {
      ...input,
      acknowledged_warnings: ['CREDIT_LIMIT:11'],
    });

    expect(
      backend
        .requestsFor('receipt_post')
        .map((r) => (r as { acknowledged_warnings: string[] }).acknowledged_warnings),
    ).toEqual([[], ['CREDIT_LIMIT:11']]);
    expect(posted.receipt.number).toBe('RCP-0003');
  });

  it('a replayed post with the same request id reaches the backend with the same key', async () => {
    const backend = new FakeBackend()
      .on('customers_get', () => customer())
      .on('receipt_post', () => ({
        receipt: backendReceipt(),
        journal_number: 'JV-1',
        warnings: [],
      }));
    const input = {
      customer_id: 11,
      tenders: [{ kind: 'CASH' as const, amount: 50000 }],
      client_request_id: 'rcp-1',
    };

    await bridge(backend).call('receipt_post', input);
    await bridge(backend).call('receipt_post', input);

    const keys = backend
      .requestsFor('receipt_post')
      .map((r) => (r as { client_request_id: string }).client_request_id);
    expect(keys).toEqual(['rcp-1', 'rcp-1']);
  });

  it('a cheque receipt whose bank is not in the active list is refused before the post', async () => {
    const backend = withBanks(new FakeBackend()).on('receipt_post', () => ({
      receipt: backendReceipt(),
      journal_number: 'JV-1',
      warnings: [],
    }));

    const err = await bridge(backend)
      .call('receipt_post', {
        customer_id: 11,
        tenders: [
          {
            kind: 'CHEQUE',
            amount: 50000,
            cheque: { bank: 'Nowhere Bank', branch: '', cheque_no: '1', cheque_date: '2026-12-20' },
          },
        ],
        client_request_id: 'rcp-1',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'tenders' } });
    expect(backend.count('receipt_post')).toBe(0);
  });

  it('a backend refusal passes through with its code', async () => {
    const backend = new FakeBackend()
      .on('customers_get', () => customer())
      .on('receipt_post', () => {
        throw backendError('NOT_FOUND', 'Customer not found');
      });

    const err = await bridge(backend)
      .call('receipt_post', { customer_id: 11, tenders: [], client_request_id: 'rcp-1' })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'NOT_FOUND' });
  });
});

describe('receivables: open items, ledger and ageing', () => {
  it('open items carry the customer id, and a settled item is listed only when asked', async () => {
    const backend = new FakeBackend().on('ar_open_items', () => ({
      customer_id: 11,
      as_of: '2026-12-16',
      items: [
        backendArItem({ entry_id: 71, status: 'PARTLY_PAID' }),
        backendArItem({
          entry_id: 72,
          doc_no: 'INV-0040',
          status: 'SETTLED',
          open_amount: 0,
          overdue_days: null,
        }),
      ],
      balance: 50000,
    }));

    const open = await bridge(backend).call<unknown, ArOpenItem[]>('ar_open_items', {
      customer_id: 11,
    });
    const all = await bridge(backend).call<unknown, ArOpenItem[]>('ar_open_items', {
      customer_id: 11,
      include_settled: true,
    });

    expect(backend.requestsFor('ar_open_items')).toEqual([
      { customer_id: 11 },
      { customer_id: 11 },
    ]);
    expect(open.map((i) => i.id)).toEqual([71]);
    expect(open[0]).toMatchObject({
      customer_id: 11,
      doc_type: 'INVOICE',
      doc_id: 42,
      doc_date: '2026-12-01',
      overdue_days: 0,
    });
    expect(all.map((i) => i.id)).toEqual([71, 72]);
    expect(all[1]).toMatchObject({ overdue_days: 0, due_date: '2026-12-31' });
  });

  it('the ledger starts from the brought-forward balance when it is not zero, then lists the lines', async () => {
    const backend = new FakeBackend().on('ar_ledger', () => ({
      customer_id: 11,
      opening_balance: 20000,
      lines: [
        backendLedgerLine({
          debit: 0,
          credit: 5000,
          running_balance: 15000,
          doc_type: 'RECEIPT',
          doc_no: 'RCP-0003',
        }),
      ],
      closing_balance: 15000,
    }));

    const res = await bridge(backend).call<unknown, ArEntry[]>('ar_ledger', {
      customer_id: 11,
      from: '2026-12-01',
      to: '2026-12-16',
    });

    expect(backend.requestsFor('ar_ledger')).toEqual([
      { customer_id: 11, from: '2026-12-01', to: '2026-12-16' },
    ]);
    expect(res.map((e) => [e.doc_type, e.running_balance])).toEqual([
      ['BALANCE', 20000],
      ['RECEIPT', 15000],
    ]);
    expect(res[1]).toMatchObject({ credit: 5000, doc_no: 'RCP-0003', customer_id: 11 });
  });

  it('a zero opening balance adds no brought-forward row', async () => {
    const backend = new FakeBackend().on('ar_ledger', () => ({
      customer_id: 11,
      opening_balance: 0,
      lines: [backendLedgerLine()],
      closing_balance: 100000,
    }));

    const res = await bridge(backend).call<unknown, ArEntry[]>('ar_ledger', { customer_id: 11 });

    expect(res.map((e) => e.doc_type)).toEqual(['INVOICE']);
    expect(backend.requestsFor('ar_ledger')).toEqual([{ customer_id: 11 }]);
  });

  it('ageing names the columns: not yet due, one per limit, and the last column; the totals and grand total follow', async () => {
    const backend = new FakeBackend().on('ar_ageing', () => ({
      as_of: '2026-12-16',
      basis: 'DUE',
      bucket_limits: [30, 60],
      rows: [backendAgeingRow({ columns: [0, 50000, 0, 0], total: 50000 })],
      totals: backendAgeingRow({
        customer_id: 0,
        customer_code: '',
        customer_name: '',
        columns: [0, 50000, 0, 0],
        total: 50000,
      }),
      control_balance: 50000,
    }));

    const res = await bridge(backend).call<unknown, ArAgeingResult>('ar_ageing', {
      as_of: '2026-12-16',
    });

    expect(backend.requestsFor('ar_ageing')).toEqual([{ as_of: '2026-12-16' }]);
    expect(res.buckets.map((b) => [b.key, b.max_days])).toEqual([
      ['not_due', 0],
      ['d30', 30],
      ['d60', 60],
      ['beyond', null],
    ]);
    expect(res.rows[0]).toMatchObject({
      code: 'A0011',
      name: 'Nimal Fernando',
      total: 50000,
      buckets: { d30: 50000 },
    });
    expect(res.totals).toEqual({ not_due: 0, d30: 50000, d60: 0, beyond: 0 });
    expect(res.grand_total).toBe(50000);
  });
});

describe('cheques', () => {
  it('the register is searched by the backend filters, and the query is matched to the cheque number', async () => {
    const backend = new FakeBackend().on('cheques_search', () => ({
      cheques: [backendChequeRow({ id: 21 })],
    }));

    const res = await bridge(backend).call<unknown, Cheque[]>('cheques_search', {
      query: ' 004512 ',
      status: 'PDC',
      direction: 'IN',
      party_id: 11,
      limit: 50,
    });

    expect(backend.requestsFor('cheques_search')).toEqual([
      { direction: 'IN', status: 'PDC', customer_id: 11, cheque_no: '004512', limit: 50 },
    ]);
    expect(res).toHaveLength(1);
    expect(res[0]).toMatchObject({
      id: 21,
      direction: 'IN',
      status: 'PDC',
      bank: 'Bank of Ceylon',
      customer_name: 'Nimal Fernando',
      cheque_no: '004512',
      amount: 75000,
      received_date: '',
      source_no: '',
    });
  });

  it('a payable party filter is the supplier on an issued cheque', async () => {
    const backend = new FakeBackend().on('cheques_search', () => ({ cheques: [] }));

    await bridge(backend).call('cheques_search', { direction: 'OUT', party_id: 4 });

    expect(backend.requestsFor('cheques_search')).toEqual([{ direction: 'OUT', supplier_id: 4 }]);
  });

  it('a party filter with no direction is refused, since the party side is not known', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('cheques_search', { party_id: 4 })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'direction' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('the due filter is applied to held cheques only, in the terms of the PDC register', async () => {
    const rows = [
      backendChequeRow({ id: 1, status: 'PDC', days_until_due: 0 }),
      backendChequeRow({ id: 2, status: 'PDC', days_until_due: -3 }),
      backendChequeRow({ id: 3, status: 'PDC', days_until_due: 5 }),
      backendChequeRow({ id: 4, status: 'PDC', days_until_due: 30 }),
      backendChequeRow({ id: 5, status: 'CLEARED', days_until_due: 0 }),
    ];
    const backend = new FakeBackend().on('cheques_search', () => ({ cheques: rows }));
    const b = bridge(backend);

    const idsFor = async (due: 'ALL' | 'TODAY' | 'OVERDUE' | 'NEXT7') =>
      (await b.call<unknown, Cheque[]>('cheques_search', { due })).map((c) => c.id);

    expect(await idsFor('ALL')).toEqual([1, 2, 3, 4, 5]);
    expect(await idsFor('TODAY')).toEqual([1]);
    expect(await idsFor('OVERDUE')).toEqual([2]);
    expect(await idsFor('NEXT7')).toEqual([3]);
  });

  it('clearing a cheque is the backend cheque_clear, and the cheque is returned as the register shows it', async () => {
    const backend = new FakeBackend().on('cheque_clear', () =>
      backendChequeDetail({ id: 21, status: 'CLEARED' }),
    );

    const res = await bridge(backend).call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'CLEAR',
    });

    expect(backend.requestsFor('cheque_clear')).toEqual([{ cheque_id: 21 }]);
    expect(res).toMatchObject({ id: 21, status: 'CLEARED' });
  });

  it('a deposit makes a draft of the chosen cheques and posts it; the cheque is read back from the deposit', async () => {
    const backend = new FakeBackend()
      .on('bank_deposit_create', () => depositDetail({ deposit: depositRow({ id: 40 }) }))
      .on('bank_deposit_post', () =>
        depositDetail({
          deposit: depositRow({ id: 40, status: 'POSTED', number: 'DEP-000001' }),
          cheques: [backendChequeRow({ id: 21, status: 'DEPOSITED' })],
        }),
      )
      .on('cheque_get', () => backendChequeDetail({ id: 21, cheque_date: '2026-12-10' }));

    const res = await bridge(backend).call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'DEPOSIT',
      bank_account_id: 5,
      business_date: '2026-12-16',
    });

    expect(backend.requestsFor('bank_deposit_create')).toEqual([
      {
        client_request_id: NEW_ID,
        bank_account_id: 5,
        business_date: '2026-12-16',
        cheque_ids: [21],
        cash_total: 0,
      },
    ]);
    expect(backend.requestsFor('bank_deposit_post')).toEqual([
      { deposit_id: 40, acknowledged_warnings: [] },
    ]);
    expect(res).toMatchObject({ id: 21, status: 'DEPOSITED' });
  });

  it('a deposit with no bank account is refused before any call', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('cheque_action', { cheque_id: 21, action: 'DEPOSIT', business_date: '2026-12-16' })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'bank_account_id' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('a cheque dated after the deposit day draft is kept and the approval is asked for, bound to the deposit', async () => {
    const backend = new FakeBackend()
      .on('cheque_get', () => backendChequeDetail({ id: 21, cheque_date: '2026-12-20' }))
      .on('bank_deposit_create', () => depositDetail({ deposit: depositRow({ id: 40 }) }));

    const err = await bridge(backend)
      .call('cheque_action', {
        cheque_id: 21,
        action: 'DEPOSIT',
        bank_account_id: 5,
        business_date: '2026-12-16',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({
      code: 'APPROVAL_REQUIRED',
      details: {
        action: 'cheques.deposit.early',
        entity_type: 'bank_deposit',
        entity_id: 40,
        deposit_id: 40,
        cheque_ids: [21],
      },
    });
    expect(backend.sent()).not.toContain('bank_deposit_post');
  });

  it('the retry posts the same draft with the approval token and does not make a second deposit', async () => {
    const backend = new FakeBackend().on('bank_deposit_post', () =>
      depositDetail({
        deposit: depositRow({ id: 40, status: 'POSTED' }),
        cheques: [backendChequeRow({ id: 21, status: 'DEPOSITED' })],
      }),
    );

    const res = await bridge(backend).call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'DEPOSIT',
      deposit_id: 40,
      approval_token: 'tok-early',
    });

    expect(backend.sent()).toEqual(['bank_deposit_post']);
    expect(backend.requestsFor('bank_deposit_post')).toEqual([
      { deposit_id: 40, approval_token: 'tok-early', acknowledged_warnings: [] },
    ]);
    expect(res).toMatchObject({ id: 21, status: 'DEPOSITED' });
  });

  it('a return sends the reason, the charges, the recovery choice and the note; the cheque comes back returned', async () => {
    const backend = new FakeBackend().on('cheque_return', () => ({
      cheque: backendChequeDetail({ id: 21, status: 'RETURNED' }),
      journal_number: 'JV-000007',
      customer_debit_entry_id: 9,
    }));

    const res = await bridge(backend).call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'RETURN',
      return_reason: 'SIGNATURE',
      charges: 50000,
      recover: true,
      reason: ' Bounced ',
      business_date: '2026-12-16',
    });

    expect(backend.requestsFor('cheque_return')).toEqual([
      {
        cheque_id: 21,
        reason: 'SIGNATURE',
        charges: 50000,
        recover: true,
        business_date: '2026-12-16',
        note: 'Bounced',
      },
    ]);
    expect(res).toMatchObject({ id: 21, status: 'RETURNED' });
  });

  it('a return with no reason is refused before the backend is called', async () => {
    const backend = new FakeBackend();

    const err = await bridge(backend)
      .call('cheque_action', { cheque_id: 21, action: 'RETURN' })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ details: { field: 'return_reason' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('a redeposit makes a new deposit with its own request id and the chosen bank account', async () => {
    const backend = new FakeBackend().on('cheque_redeposit', () => ({
      deposit: depositDetail({ deposit: depositRow({ id: 41, status: 'POSTED' }) }),
      cheque: backendChequeDetail({ id: 21, status: 'DEPOSITED' }),
    }));

    const res = await bridge(backend).call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'REDEPOSIT',
      bank_account_id: 6,
      business_date: '2026-12-18',
    });

    expect(backend.requestsFor('cheque_redeposit')).toEqual([
      {
        client_request_id: NEW_ID,
        cheque_id: 21,
        bank_account_id: 6,
        business_date: '2026-12-18',
      },
    ]);
    expect(res).toMatchObject({ id: 21, status: 'DEPOSITED' });
  });

  it('closing and cancelling an issued cheque need a reason, and send it', async () => {
    const backend = new FakeBackend()
      .on('cheque_close', () => backendChequeDetail({ id: 21, status: 'CLOSED' }))
      .on('cheque_issued_cancel', () => backendChequeDetail({ id: 22, status: 'CANCELLED' }));
    const b = bridge(backend);

    const closed = await b.call<unknown, Cheque>('cheque_action', {
      cheque_id: 21,
      action: 'CLOSE',
      reason: 'Customer settled in cash',
    });
    const cancelled = await b.call<unknown, Cheque>('cheque_action', {
      cheque_id: 22,
      action: 'ISSUED_CANCEL',
      reason: 'Wrong payee',
    });
    const noReason = await b
      .call('cheque_action', { cheque_id: 21, action: 'CLOSE', reason: '  ' })
      .catch((e: unknown) => e);

    expect(backend.requestsFor('cheque_close')).toEqual([
      { cheque_id: 21, reason: 'Customer settled in cash' },
    ]);
    expect(backend.requestsFor('cheque_issued_cancel')).toEqual([
      { cheque_id: 22, reason: 'Wrong payee' },
    ]);
    expect(closed).toMatchObject({ status: 'CLOSED' });
    expect(cancelled).toMatchObject({ status: 'CANCELLED' });
    expect(noReason).toMatchObject({ details: { field: 'reason' } });
  });

  it('the bank accounts list passes the inactive filter and maps each account', async () => {
    const backend = new FakeBackend().on('bank_accounts_list', () => ({
      bank_accounts: [
        {
          id: 5,
          name: 'Main current',
          bank_id: 2,
          bank_name: 'Commercial Bank',
          branch: null,
          account_no: '1234',
          gl_account_id: 10,
          gl_account_code: '1020',
          next_cheque_no: 4600,
          is_active: true,
          row_version: 1,
        },
      ],
    }));

    const accounts = await bridge(backend).call<unknown, BankAccount[]>('bank_accounts_list', {
      include_inactive: false,
    });

    expect(backend.requestsFor('bank_accounts_list')).toEqual([{ include_inactive: false }]);
    expect(accounts).toEqual([
      {
        id: 5,
        name: 'Main current',
        bank_id: 2,
        bank_name: 'Commercial Bank',
        branch: null,
        account_no: '1234',
        gl_account_code: '1020',
        next_cheque_no: 4600,
        is_active: true,
        row_version: 1,
      },
    ]);
  });
});

function depositRow(over: Partial<BankDepositRow> = {}): BankDepositRow {
  return {
    id: 40,
    status: 'DRAFT',
    business_date: '2026-12-16',
    bank_account_id: 5,
    bank_account_name: 'Main current',
    cheque_total: 0,
    cash_total: 0,
    total: 0,
    printed_count: 0,
    ...over,
  };
}

function depositDetail(over: Partial<BankDepositDetail> = {}): BankDepositDetail {
  return { deposit: depositRow(), cheques: [], early_cheque_ids: [], warnings: [], ...over };
}
