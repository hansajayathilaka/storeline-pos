// BridgeTransport tests for the F16 ledger (F16-FR-003, FR-030, FR-032). The bank picker reads the BANK
// reference list (active entries only); cash accounts come back unwrapped; a bank account keeps its
// row version so an edit can be checked for conflicts; the books and the reconciliation pass the
// backend's shapes through unchanged.
import { describe, expect, it } from 'vitest';
import type { BackendResponse } from './backend';
import { BridgeTransport } from './BridgeTransport';
import { backendRef, FakeBackend } from './testing';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-ledger-1');
}

type BBank = BackendResponse<'bank_accounts_update'>;

function backendBankAccount(over: Partial<BBank> = {}): BBank {
  return {
    id: 7,
    name: 'Sampath current',
    bank_id: 5,
    bank_name: 'Sampath',
    branch: 'Galle',
    account_no: '0012',
    gl_account_id: 21,
    gl_account_code: '1120',
    next_cheque_no: 1001,
    is_active: true,
    row_version: 4,
    ...over,
  };
}

describe('BridgeTransport F16 ledger', () => {
  it('f16_fr_003_bank_refs_lists_only_active_banks_from_the_bank_reference_list', async () => {
    const backend = new FakeBackend().on('refdata_list', (req) => {
      expect(req).toEqual({ kind: 'BANK' });
      return {
        entries: [
          backendRef({ kind: 'BANK', id: 5, name: 'Sampath', is_active: true }),
          backendRef({ kind: 'BANK', id: 6, name: 'Old Bank', is_active: false }),
        ],
      } as BackendResponse<'refdata_list'>;
    });
    const banks = await bridge(backend).call<unknown, { id: number; name: string }[]>(
      'bank_refs_list',
      {},
    );
    expect(banks).toEqual([{ id: 5, name: 'Sampath' }]);
  });

  it('f16_fr_003_cash_accounts_list_is_unwrapped', async () => {
    const backend = new FakeBackend().on(
      'cash_accounts_list',
      () =>
        ({
          cash_accounts: [
            {
              id: 2,
              name: 'Till',
              gl_account_id: 11,
              gl_account_code: '1010',
              is_active: true,
              row_version: 1,
            },
          ],
        }) as unknown as BackendResponse<'cash_accounts_list'>,
    );
    const rows = await bridge(backend).call<unknown, { name: string }[]>('cash_accounts_list', {
      include_inactive: false,
    });
    expect(rows.map((r) => r.name)).toEqual(['Till']);
  });

  it('f16_fr_003_bank_account_update_keeps_the_row_version_and_bank', async () => {
    const backend = new FakeBackend().on('bank_accounts_update', () => backendBankAccount());
    const res = await bridge(backend).call<unknown, { row_version?: number; bank_id: number }>(
      'bank_accounts_update',
      { id: 7, name: 'Sampath current', row_version: 3 },
    );
    expect(res.row_version).toBe(4);
    expect(res.bank_id).toBe(5);
  });

  it('f16_fr_030_cash_book_request_passes_the_account_and_range_through', async () => {
    const backend = new FakeBackend().on(
      'cash_book',
      () =>
        ({
          kind: 'CASH',
          account_id: 2,
          account_name: 'Till',
          gl_account_id: 11,
          gl_account_code: '1010',
          from_date: '2026-12-01',
          to_date: '2026-12-16',
          opening_balance: 0,
          receipts: 0,
          payments: 0,
          closing_balance: 0,
          lines: [],
        }) as BackendResponse<'cash_book'>,
    );
    await bridge(backend).call('cash_book', {
      account_id: 2,
      from_date: '2026-12-01',
      to_date: '2026-12-16',
    });
    expect(backend.calls.at(-1)?.req).toEqual({
      account_id: 2,
      from_date: '2026-12-01',
      to_date: '2026-12-16',
    });
  });

  it('f16_fr_032_bank_rec_list_is_passed_through', async () => {
    const backend = new FakeBackend().on(
      'bank_rec_list',
      () =>
        ({
          reconciliations: [],
        }) as BackendResponse<'bank_rec_list'>,
    );
    const res = await bridge(backend).call<unknown, { reconciliations: unknown[] }>(
      'bank_rec_list',
      { status: 'DRAFT' },
    );
    expect(res.reconciliations).toEqual([]);
    expect(backend.calls.at(-1)?.cmd).toBe('bank_rec_list');
  });
  it('f16_fr_040_periods_list_is_passed_through', async () => {
    const backend = new FakeBackend().on(
      'periods_list',
      () =>
        ({
          fiscal_years: [
            {
              id: 1,
              name: '2026/27',
              start_date: '2026-04-01',
              end_date: '2027-03-31',
              status: 'OPEN',
              periods: [],
            },
          ],
        }) as BackendResponse<'periods_list'>,
    );
    const res = await bridge(backend).call<unknown, { fiscal_years: { name: string }[] }>(
      'periods_list',
      {},
    );
    expect(res.fiscal_years.map((y) => y.name)).toEqual(['2026/27']);
    expect(backend.calls.at(-1)?.cmd).toBe('periods_list');
  });

  it('f16_fr_042_year_close_request_keeps_the_request_id_and_acknowledgements', async () => {
    const backend = new FakeBackend().on(
      'year_close',
      () =>
        ({
          fiscal_year: { id: 1, name: '2026/27', status: 'LOCKED', periods: [] },
          closing_entry_number: 'JE-000010',
          net_profit: 60000,
          drawings_to_capital: 0,
          warnings: [],
        }) as unknown as BackendResponse<'year_close'>,
    );
    const res = await bridge(backend).call<unknown, { closing_entry_number: string | null }>(
      'year_close',
      {
        client_request_id: 'yc-1',
        fiscal_year_id: 1,
        acknowledged_warnings: ['BANK_NOT_RECONCILED:1100'],
      },
    );
    expect(res.closing_entry_number).toBe('JE-000010');
    expect(backend.calls.at(-1)?.req).toEqual({
      client_request_id: 'yc-1',
      fiscal_year_id: 1,
      acknowledged_warnings: ['BANK_NOT_RECONCILED:1100'],
    });
  });
});
