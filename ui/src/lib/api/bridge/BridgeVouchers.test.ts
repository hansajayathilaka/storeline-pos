// BridgeTransport tests for F16 manual vouchers and the general journal (F16-FR-020..023) and the
// F17 tax commands (settings, codes and rates, reports, settlement voucher). The bridge passes the
// requests through unchanged, so each test pins the command name and the payload the backend sees,
// and that a backend answer comes back as the screens expect it.
import { describe, expect, it } from 'vitest';
import type { BackendResponse } from './backend';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend } from './testing';
import { ApiFault } from '../transport';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-vouchers-1');
}

type BVoucher = BackendResponse<'gl_voucher_post'>;

function backendVoucher(over: Partial<BVoucher> = {}): BVoucher {
  return {
    id: 11,
    number: 'PV-000001',
    kind: 'PAYMENT',
    method: 'CHEQUE',
    business_date: '2026-12-10',
    cash_account_id: null,
    bank_account_id: 2,
    to_cash_account_id: null,
    to_bank_account_id: null,
    cheque_no: '1001',
    payee: 'Landlord',
    narration: 'Rent',
    total: 2_500_000,
    status: 'POSTED',
    journal_entry_id: 41,
    journal_entry_number: 'JE-000041',
    lines: [],
    ...over,
  } as BVoucher;
}

describe('BridgeTransport F16 vouchers and journal', () => {
  it('f16_fr_020_voucher_post_sends_the_request_and_returns_the_voucher', async () => {
    const backend = new FakeBackend().on('gl_voucher_post', () => backendVoucher());
    const req = {
      client_request_id: 'pv-1',
      kind: 'PAYMENT',
      business_date: '2026-12-10',
      method: 'CHEQUE',
      bank_account_id: 2,
      lines: [{ account_id: 40, amount: 2_500_000 }],
      payee: 'Landlord',
    };
    const res = await bridge(backend).call<unknown, BVoucher>('gl_voucher_post', req);
    expect(backend.requestsFor('gl_voucher_post')).toEqual([req]);
    expect(res.number).toBe('PV-000001');
    expect(res.cheque_no).toBe('1001');
  });

  it('f16_fr_020_voucher_list_sends_the_kind_filter_and_the_page', async () => {
    const backend = new FakeBackend().on('gl_vouchers_list', () => ({
      vouchers: [backendVoucher()],
      total_count: 1,
    }));
    const res = await bridge(backend).call<unknown, { total_count: number }>('gl_vouchers_list', {
      kind: 'PAYMENT',
      limit: 50,
    });
    expect(backend.requestsFor('gl_vouchers_list')).toEqual([{ kind: 'PAYMENT', limit: 50 }]);
    expect(res.total_count).toBe(1);
  });

  it('f16_fr_020_voucher_get_and_reverse_pass_the_voucher_id_and_reason', async () => {
    const backend = new FakeBackend()
      .on('gl_voucher_get', () => backendVoucher())
      .on('gl_voucher_reverse', () => backendVoucher({ status: 'REVERSED' }));
    await bridge(backend).call('gl_voucher_get', { voucher_id: 11 });
    const reversed = await bridge(backend).call<unknown, BVoucher>('gl_voucher_reverse', {
      id: 11,
      reason: 'Written in error',
      business_date: '2026-12-11',
    });
    expect(backend.requestsFor('gl_voucher_get')).toEqual([{ voucher_id: 11 }]);
    expect(reversed.status).toBe('REVERSED');
  });

  it('f16_fr_023_journal_post_sends_both_sides_of_every_line', async () => {
    const backend = new FakeBackend().on('gl_journal_post', () => ({
      id: 41,
      number: 'JV-000001',
      business_date: '2026-12-10',
      period_id: 1,
      source_type: 'JOURNAL',
      source_id: null,
      narration: 'Accrual',
      status: 'POSTED',
      reversal_of_id: null,
      created_at: '2026-12-10T10:00:00Z',
      total: 40_000,
      lines: [],
    }));
    const req = {
      client_request_id: 'jv-1',
      business_date: '2026-12-10',
      narration: 'Accrual',
      lines: [
        { account_id: 62, debit: 40_000, credit: 0 },
        { account_id: 24, debit: 0, credit: 40_000, party_type: 'SUPPLIER', party_id: 3 },
      ],
    };
    const res = await bridge(backend).call<unknown, { number: string }>('gl_journal_post', req);
    expect(backend.requestsFor('gl_journal_post')).toEqual([req]);
    expect(res.number).toBe('JV-000001');
  });

  it('f16_fr_054_the_journal_register_asks_for_the_journal_source_only', async () => {
    const backend = new FakeBackend().on('day_book', () => ({ entries: [], total_count: 0 }));
    await bridge(backend).call('day_book', { source_type: 'JOURNAL', limit: 50 });
    expect(backend.requestsFor('day_book')).toEqual([{ source_type: 'JOURNAL', limit: 50 }]);
  });

  it('a backend refusal reaches the screen as an ApiFault with its code', async () => {
    const backend = new FakeBackend().on('gl_journal_post', () => {
      throw new ApiFault({ code: 'VALIDATION', message: 'Debits and credits must agree' });
    });
    await expect(
      bridge(backend).call('gl_journal_post', {
        client_request_id: 'jv-bad',
        business_date: '2026-12-10',
        narration: 'x',
        lines: [],
      }),
    ).rejects.toMatchObject({ code: 'VALIDATION', message: 'Debits and credits must agree' });
  });
});

describe('BridgeTransport F17 tax', () => {
  it('f17_fr_001_tax_settings_and_disable_send_an_empty_request', async () => {
    const settings = {
      enabled: false,
      price_basis: 'INCLUSIVE',
      invoice_mode: 'ON_REQUEST',
      effective_from: undefined,
    };
    const backend = new FakeBackend()
      .on('tax_settings_get', () => settings as BackendResponse<'tax_settings_get'>)
      .on('tax_disable', () => settings as BackendResponse<'tax_disable'>);
    await bridge(backend).call('tax_settings_get', {});
    await bridge(backend).call('tax_disable', {});
    expect(backend.requestsFor('tax_settings_get')).toEqual([{}]);
    expect(backend.requestsFor('tax_disable')).toEqual([{}]);
  });

  it('f17_fr_009_enable_validate_only_sends_the_flag_and_returns_the_problems', async () => {
    const backend = new FakeBackend().on(
      'tax_enable',
      () =>
        ({
          enabled: false,
          errors: [
            { field: 'tax_registration_no', code: 'REQUIRED', message: 'Give the tax number' },
          ],
          settings: { enabled: false, price_basis: 'INCLUSIVE', invoice_mode: 'ON_REQUEST' },
        }) as BackendResponse<'tax_enable'>,
    );
    const res = await bridge(backend).call<unknown, { errors: { field: string }[] }>('tax_enable', {
      effective_from: '2027-01-01',
      validate_only: true,
    });
    expect(backend.requestsFor('tax_enable')).toEqual([
      { effective_from: '2027-01-01', validate_only: true },
    ]);
    expect(res.errors[0]?.field).toBe('tax_registration_no');
  });

  it('f17_fr_002_codes_create_and_rate_add_pass_the_request_through', async () => {
    const backend = new FakeBackend()
      .on('tax_codes_create', () => ({ id: 9 }) as unknown as BackendResponse<'tax_codes_create'>)
      .on('tax_rates_add', () => ({ id: 9 }) as unknown as BackendResponse<'tax_rates_add'>);
    const create = {
      client_request_id: 'tc-1',
      code: 'LEVY',
      name: 'Turnover levy',
      kind: 'TURNOVER_LEVY',
      recoverable: false,
    };
    await bridge(backend).call('tax_codes_create', create);
    await bridge(backend).call('tax_rates_add', {
      client_request_id: 'tr-1',
      tax_code_id: 9,
      effective_from: '2027-01-01',
      rate_bp: 50,
    });
    expect(backend.requestsFor('tax_codes_create')).toEqual([create]);
    expect(backend.requestsFor('tax_rates_add')[0]).toMatchObject({ rate_bp: 50 });
  });

  it('f17_fr_007_reports_and_the_summary_pass_the_period_through', async () => {
    const backend = new FakeBackend().on(
      'tax_report_summary',
      () =>
        ({
          output_tax: 18_000,
          recoverable_input_tax: 0,
          non_recoverable_input_tax: 0,
          net_payable: 18_000,
          turnover_levy: 0,
        }) as BackendResponse<'tax_report_summary'>,
    );
    const res = await bridge(backend).call<unknown, { net_payable: number }>('tax_report_summary', {
      from: '2026-12-01',
      to: '2026-12-31',
    });
    expect(backend.requestsFor('tax_report_summary')).toEqual([
      { from: '2026-12-01', to: '2026-12-31' },
    ]);
    expect(res.net_payable).toBe(18_000);
  });

  it('f17_s8_settlement_preview_and_settle_pass_the_account_through', async () => {
    const backend = new FakeBackend()
      .on(
        'tax_settlement_preview',
        () =>
          ({
            business_date: '2026-12-15',
            output_payable: 18_000,
            input_recoverable: 0,
            difference: 18_000,
          }) as BackendResponse<'tax_settlement_preview'>,
      )
      .on(
        'tax_settle',
        () => ({ id: 77, number: 'JE-000077' }) as unknown as BackendResponse<'tax_settle'>,
      );
    const preview = await bridge(backend).call<unknown, { difference: number }>(
      'tax_settlement_preview',
      {},
    );
    const entry = await bridge(backend).call<unknown, { number: string }>('tax_settle', {
      client_request_id: 'ts-1',
      cash_account_id: 4,
    });
    expect(preview.difference).toBe(18_000);
    expect(backend.requestsFor('tax_settle')).toEqual([
      { client_request_id: 'ts-1', cash_account_id: 4 },
    ]);
    expect(entry.number).toBe('JE-000077');
  });
});
