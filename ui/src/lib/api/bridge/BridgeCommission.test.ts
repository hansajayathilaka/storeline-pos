// BridgeTransport tests for the F15 mechanic card, the tier settlement, the commission payment and the
// payment reversal (UI wiring for F15-FR-025 and F15-FR-030). The bridge must send the request id and
// the account the method needs, put the statement's entries on the card (newest first), and turn a
// reversal into the screen's shape. A refused reversal reaches the screen as a fault with its reason.
import { describe, expect, it } from 'vitest';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendCommissionEntry,
  backendCommissionPayment,
  backendCommissionSettlement,
  backendCommissionStatement,
  backendError,
  backendMechanic,
  backendMechanicCard,
} from './testing';

const NEW_ID = 'req-commission-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

describe('mechanic card: the statement entries are on the card', () => {
  it('f15_fr_030_card_lists_the_statement_entries_newest_first', async () => {
    const backend = new FakeBackend()
      .on('mechanics_card', () => backendMechanicCard({ mechanic: backendMechanic({ id: 1 }) }))
      .on('commission_statement', () =>
        backendCommissionStatement({
          lines: [
            {
              entry: backendCommissionEntry({ id: 1, business_date: '2026-12-01', amount: 5_000 }),
              rate_bp: 500,
            },
            {
              entry: backendCommissionEntry({
                id: 2,
                kind: 'TIER_ADJUST',
                business_date: '2026-12-15',
                tier_month: '2026-11',
                status: 'PAID',
                payment_id: 7,
                amount: 1_000,
              }),
              rate_bp: 0,
            },
          ],
        }),
      );
    const card = await bridge(backend).call<{ id: number }, unknown>('mechanics_card', { id: 1 });
    const entries = (
      card as { entries: { id: number; kind?: string; payment_id?: number | null }[] }
    ).entries;
    expect(entries.map((e) => e.id)).toEqual([2, 1]);
    expect(entries[0]).toMatchObject({ kind: 'TIER_ADJUST', payment_id: 7 });
    expect(backend.requestsFor('commission_statement')).toEqual([{ mechanic_id: 1 }]);
  });
});

describe('tier settlement', () => {
  it('f15_fr_025_settle_sends_the_month_and_a_request_id', async () => {
    const backend = new FakeBackend().on('commission_tier_settle', () =>
      backendCommissionSettlement(),
    );
    const res = await bridge(backend).call<
      { mechanic_id: number; month: string },
      { adjustment: number; commission: number }
    >('mechanics_tier_settle', { mechanic_id: 1, month: '2026-11' });
    expect(res).toMatchObject({ commission: 33_000, adjustment: 1_000 });
    expect(backend.requestsFor('commission_tier_settle')).toEqual([
      { client_request_id: NEW_ID, mechanic_id: 1, month: '2026-11' },
    ]);
  });

  it('f15_fr_025_a_refused_settlement_reaches_the_screen_with_its_reason', async () => {
    const backend = new FakeBackend().on('commission_tier_settle', () => {
      throw backendError('CONFLICT', 'The month is still open.', { reason: 'MONTH_OPEN' });
    });
    const err = await bridge(backend)
      .call('mechanics_tier_settle', { mechanic_id: 1, month: '2026-12' })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect((err as ApiFault).details).toEqual({ reason: 'MONTH_OPEN' });
  });
});

describe('commission payment', () => {
  it('f15_fr_030_cash_payment_sends_the_cash_account_only', async () => {
    const backend = new FakeBackend().on('commission_payment_post', () =>
      backendCommissionPayment(),
    );
    const res = await bridge(backend).call<unknown, { number: string; reversed: boolean }>(
      'mechanics_pay',
      { mechanic_id: 1, method: 'CASH', cash_account_id: 1, bank_account_id: null },
    );
    expect(res).toMatchObject({ number: 'CP-000001', reversed: false });
    expect(backend.requestsFor('commission_payment_post')).toEqual([
      { client_request_id: NEW_ID, mechanic_id: 1, method: 'CASH', cash_account_id: 1 },
    ]);
  });

  it('f15_fr_030_set_off_payment_sends_no_account', async () => {
    const backend = new FakeBackend().on('commission_payment_post', () =>
      backendCommissionPayment({ method: 'SETOFF', cash_account_id: null }),
    );
    await bridge(backend).call('mechanics_pay', {
      mechanic_id: 1,
      method: 'SETOFF',
      cash_account_id: null,
      bank_account_id: null,
    });
    expect(backend.requestsFor('commission_payment_post')).toEqual([
      { client_request_id: NEW_ID, mechanic_id: 1, method: 'SETOFF' },
    ]);
  });

  it('f15_fr_030_reversal_sends_the_reason_and_returns_the_reversed_payment', async () => {
    const backend = new FakeBackend().on('commission_payment_reverse', () =>
      backendCommissionPayment({
        reversal: {
          business_date: '2026-12-15',
          reason: 'Wrong mechanic',
          journal_number: 'JE-000002',
        },
      }),
    );
    const res = await bridge(backend).call<unknown, { reversed: boolean; reversal_reason: string }>(
      'mechanics_payment_reverse',
      { payment_id: 1, reason: 'Wrong mechanic' },
    );
    expect(res).toMatchObject({ reversed: true, reversal_reason: 'Wrong mechanic' });
    expect(backend.requestsFor('commission_payment_reverse')).toEqual([
      { client_request_id: NEW_ID, payment_id: 1, reason: 'Wrong mechanic' },
    ]);
  });

  it('f15_br_003_a_refused_reversal_reaches_the_screen_with_its_reason', async () => {
    const backend = new FakeBackend().on('commission_payment_reverse', () => {
      throw backendError('CONFLICT', 'Already reversed.', { reason: 'ALREADY_REVERSED' });
    });
    const err = await bridge(backend)
      .call('mechanics_payment_reverse', { payment_id: 1, reason: 'Again' })
      .catch((e: unknown) => e);
    expect((err as ApiFault).details).toEqual({ reason: 'ALREADY_REVERSED' });
  });
});
