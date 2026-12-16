// BridgeTransport tests for the F06 day summary and cash-up (UI wiring slice 7). The day summary and
// the cash-up pass straight through: the backend returns the screen's shapes. What the bridge must get
// right is what it sends (the filters, the approval token, the request id) and that a refusal for a
// difference reaches the screen as a fault with its details.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError } from './testing';
import type { CashUp, CashUpDraft, DaySummary } from '../contract/receivables';

const NEW_ID = 'req-cash-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

function draft(over: Partial<CashUpDraft> = {}): CashUpDraft {
  return {
    business_date: '2026-12-15',
    user_id: 2,
    user_name: 'User CSH1',
    expected_cash: 5_000,
    denominations: [
      { value: 500_000, count: 0 },
      { value: 5_000, count: 1 },
    ],
    note: '',
    ...over,
  };
}

function summary(over: Partial<DaySummary> = {}): DaySummary {
  return {
    business_date: '2026-12-15',
    user_id: null,
    user_name: '',
    invoice_count: 2,
    gross_sales: 10_000,
    net_sales: 10_000,
    cash_sales: 8_000,
    credit_sales: 2_000,
    returns: 5_000,
    cheques: 0,
    card: 0,
    receipts_on_account: 1_500,
    cash_receipts: 1_500,
    expected_cash: 4_500,
    available_users: [{ id: 1, code: 'OWNER1', full_name: 'Shop Owner' }],
    ...over,
  };
}

describe('F06 day summary (sales_day_summary)', () => {
  it('sends the date and the user filter, and returns the summary with the users to pick', async () => {
    const backend = new FakeBackend().on('sales_day_summary', (req) => {
      expect(req).toEqual({ date: '2026-12-15', user_id: 2 });
      return { ...summary(), user_id: 2, user_name: 'User CSH1' };
    });
    const res = await bridge(backend).call<unknown, DaySummary>('sales_day_summary', {
      date: '2026-12-15',
      user_id: 2,
    });
    expect(res.user_id).toBe(2);
    expect(res.expected_cash).toBe(4_500);
    expect(res.cash_receipts).toBe(1_500);
    expect(backend.sent()).toEqual(['sales_day_summary']);
  });

  it('sends no filter when the screen asks for today and every user', async () => {
    const backend = new FakeBackend().on('sales_day_summary', (req) => {
      expect(req).toEqual({});
      return summary();
    });
    const res = await bridge(backend).call<unknown, DaySummary>('sales_day_summary', {});
    expect(res.user_id).toBeNull();
    expect(res.returns).toBe(5_000);
  });

  it('a refusal (no summary permission) reaches the screen as a fault', async () => {
    const backend = new FakeBackend().on('sales_day_summary', () => {
      throw backendError('FORBIDDEN', 'You need one of the permissions');
    });
    const err = await bridge(backend)
      .call<unknown, DaySummary>('sales_day_summary', {})
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect((err as ApiFault).code).toBe('FORBIDDEN');
  });
});

describe('F06 cash-up (cash_up_create, cash_up_post)', () => {
  it("creates the draft for the screen's day and user, with the expected cash from the books", async () => {
    const backend = new FakeBackend().on('cash_up_create', (req) => {
      expect(req).toEqual({ business_date: '2026-12-15', user_id: 2 });
      return draft();
    });
    const res = await bridge(backend).call<unknown, CashUpDraft>('cash_up_create', {
      business_date: '2026-12-15',
      user_id: 2,
    });
    expect(res.expected_cash).toBe(5_000);
    expect(backend.count('cash_up_create')).toBe(1);
  });

  it('posts the counted draft with its request id and returns the posted cash-up', async () => {
    const counted = draft({ denominations: [{ value: 5_000, count: 1 }] });
    const backend = new FakeBackend().on('cash_up_post', (req) => {
      expect(req).toEqual({ draft: counted, client_request_id: 'req-cash-1' });
      return {
        ...counted,
        counted_cash: 5_000,
        difference: 0,
        approved_by: null,
        posted_at: '2026-12-15T10:00:00.000Z',
        client_request_id: 'req-cash-1',
      } satisfies CashUp;
    });
    const res = await bridge(backend).call<unknown, CashUp>('cash_up_post', {
      draft: counted,
      client_request_id: 'req-cash-1',
    });
    expect(res.difference).toBe(0);
    expect(res.approved_by).toBeNull();
  });

  it('sends the approval token with a difference, and the approver is returned', async () => {
    const counted = draft({ denominations: [{ value: 1_000, count: 1 }] });
    const backend = new FakeBackend().on('cash_up_post', (req) => {
      expect((req as { approval_token?: string }).approval_token).toBe('tok-1');
      return {
        ...counted,
        counted_cash: 1_000,
        difference: -4_000,
        approved_by: 'Shop Owner',
        posted_at: '2026-12-15T10:00:00.000Z',
        client_request_id: 'req-cash-1',
      } satisfies CashUp;
    });
    const res = await bridge(backend).call<unknown, CashUp>('cash_up_post', {
      draft: counted,
      approval_token: 'tok-1',
      client_request_id: 'req-cash-1',
    });
    expect(res.difference).toBe(-4_000);
    expect(res.approved_by).toBe('Shop Owner');
  });

  it('a difference without approval is refused with the difference in the details', async () => {
    const backend = new FakeBackend().on('cash_up_post', () => {
      throw backendError('APPROVAL_REQUIRED', 'A cash difference needs a supervisor.', {
        action: 'sales.cash_up.approve',
        difference: 1_000,
        expected: 5_000,
        counted: 6_000,
      });
    });
    const err = await bridge(backend)
      .call<unknown, CashUp>('cash_up_post', { draft: draft(), client_request_id: 'req-cash-1' })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    const fault = err as ApiFault;
    expect(fault.code).toBe('APPROVAL_REQUIRED');
    expect(fault.details).toMatchObject({ difference: 1_000, action: 'sales.cash_up.approve' });
  });
});
