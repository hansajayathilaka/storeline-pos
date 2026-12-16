import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type { ArWriteOffResult, Customer, CustomerNotePostResult, Session } from '../types';
import { MockTransport } from './MockTransport';

function mock(): MockTransport {
  return new MockTransport({ latency: 'zero', persist: false, today: '2026-12-12' });
}

async function login(m: MockTransport, code: string, pin: string): Promise<void> {
  const s = await m.call<unknown, Session>('auth_login', { user_code: code, secret: pin });
  m.setToken(s.token);
}

async function rejectionCode(p: Promise<unknown>): Promise<string> {
  try {
    await p;
  } catch (e) {
    if (isApiError(e)) return e.code;
    throw e;
  }
  throw new Error('expected rejection');
}

/** A customer with an open balance, for the note and write-off tests. */
async function customerWithBalance(m: MockTransport): Promise<Customer> {
  const list = await m.call<unknown, Customer[]>('customers_search', { query: '' });
  const found = list.find((c) => c.balance > 0);
  if (!found) throw new Error('fixture: a customer with a balance');
  return found;
}

function noteRequest(customerId: number, kind: 'CREDIT' | 'DEBIT', amount: number, key: string) {
  return {
    client_request_id: key,
    kind,
    customer_id: customerId,
    reason: 'Goods returned',
    lines: [{ description: 'Returned part', amount }],
  };
}

describe('mock: customer credit and debit notes (F10-FR-030)', () => {
  it('a credit note reduces the balance and is numbered CN-; a debit note raises it and is DN-', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const customer = await customerWithBalance(m);
    const before = customer.balance;

    const credit = await m.call<unknown, CustomerNotePostResult>(
      'customer_note_post',
      noteRequest(customer.id, 'CREDIT', 100, 'cn-1'),
    );
    expect(credit.note.number).toMatch(/^CN-\d{6}$/);
    expect(credit.note.total).toBe(100);
    const afterCredit = await m.call<unknown, Customer>('customers_get', { id: customer.id });
    expect(afterCredit.balance).toBe(before - 100);

    const debit = await m.call<unknown, CustomerNotePostResult>(
      'customer_note_post',
      noteRequest(customer.id, 'DEBIT', 250, 'dn-1'),
    );
    expect(debit.note.number).toMatch(/^DN-\d{6}$/);
    const afterDebit = await m.call<unknown, Customer>('customers_get', { id: customer.id });
    expect(afterDebit.balance).toBe(before - 100 + 250);
  });

  it('refuses a note without a reason or with a line that has no amount', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const customer = await customerWithBalance(m);
    const noReason = await rejectionCode(
      m.call('customer_note_post', {
        ...noteRequest(customer.id, 'CREDIT', 10, 'cn-2'),
        reason: ' ',
      }),
    );
    expect(noReason).toBe('VALIDATION');
    const zeroLine = await rejectionCode(
      m.call('customer_note_post', noteRequest(customer.id, 'CREDIT', 0, 'cn-3')),
    );
    expect(zeroLine).toBe('VALIDATION');
  });
});

describe('mock: bulk write-off of small balances (F10-FR-031)', () => {
  it('a dry run changes nothing; posting clears the chosen customer to zero', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const customer = await customerWithBalance(m);
    const request = {
      client_request_id: 'wo-1',
      threshold: customer.balance,
      reason: 'Small balances',
      customer_ids: [customer.id],
      dry_run: true,
    };

    const preview = await m.call<unknown, ArWriteOffResult>('ar_write_off', request);
    expect(preview.posted).toBe(false);
    expect(preview.rows.map((r) => r.customer_id)).toEqual([customer.id]);
    expect(preview.rows[0]?.note_number).toBeNull();
    const unchanged = await m.call<unknown, Customer>('customers_get', { id: customer.id });
    expect(unchanged.balance).toBe(customer.balance);

    const posted = await m.call<unknown, ArWriteOffResult>('ar_write_off', {
      ...request,
      client_request_id: 'wo-2',
      dry_run: false,
    });
    expect(posted.posted).toBe(true);
    expect(posted.rows[0]?.note_number).toMatch(/^CN-\d{6}$/);
    const cleared = await m.call<unknown, Customer>('customers_get', { id: customer.id });
    expect(cleared.balance).toBe(0);
  });

  it('refuses a user without the write-off permission', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const code = await rejectionCode(
      m.call('ar_write_off', {
        client_request_id: 'wo-3',
        threshold: 100000,
        reason: 'Small balances',
        customer_ids: [],
        dry_run: true,
      }),
    );
    expect(code).toBe('FORBIDDEN');
  });
});
