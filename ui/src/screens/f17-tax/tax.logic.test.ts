// Screen logic of the F17 tax screens. The tax rules (set-up checks, rate dating, settlement)
// are tested in Rust (crates/sl-app/tests/tax.rs); these tests pin the helpers the screens use.
import { describe, expect, it } from 'vitest';
import {
  checkTaxCodeForm,
  emptyTaxCodeForm,
  firstOfNextMonth,
  formatRate,
  kindTakesRate,
  monthStart,
  percentToBasisPoints,
  rateInForce,
  settingsValid,
  settlementAccount,
} from './tax.logic';

describe('F17-FR-008 the rate in force', () => {
  const rates = [
    { effective_from: '2026-01-01', rate_bp: 1800 },
    { effective_from: '2026-12-01', rate_bp: 1500 },
  ];
  it('f17_fr_008_the_latest_rate_on_or_before_the_date_applies', () => {
    expect(rateInForce(rates, '2026-11-30')).toBe(1800);
    expect(rateInForce(rates, '2026-12-01')).toBe(1500);
    expect(rateInForce(rates, '2027-03-01')).toBe(1500);
  });
  it('f17_fr_008_no_rate_before_the_first_one_is_in_force', () => {
    expect(rateInForce(rates, '2025-12-31')).toBeNull();
    expect(rateInForce([], '2026-01-01')).toBeNull();
  });
  it('a rate reads as a two-decimal percent', () => {
    expect(formatRate(1850)).toBe('18.50');
    expect(formatRate(0)).toBe('0.00');
  });
});

describe('percent input', () => {
  it('f17_fr_002_a_percent_becomes_basis_points', () => {
    expect(percentToBasisPoints('18')).toBe(1800);
    expect(percentToBasisPoints('18.5')).toBe(1850);
    expect(percentToBasisPoints('0.25')).toBe(25);
    expect(percentToBasisPoints(' 0 ')).toBe(0);
  });
  it('rejects text that is not a percent from 0 to 100 with at most two decimals', () => {
    expect(percentToBasisPoints('')).toBeNull();
    expect(percentToBasisPoints('abc')).toBeNull();
    expect(percentToBasisPoints('-1')).toBeNull();
    expect(percentToBasisPoints('18.555')).toBeNull();
    expect(percentToBasisPoints('101')).toBeNull();
  });
});

describe('dates for the set-up and reports', () => {
  it('F17-FR-009 tax switches on from the first of next month by default', () => {
    expect(firstOfNextMonth('2026-12-15')).toBe('2027-01-01');
    expect(firstOfNextMonth('2026-04-30')).toBe('2026-05-01');
  });
  it('a report starts on the first of the month', () => {
    expect(monthStart('2026-12-15')).toBe('2026-12-01');
  });
});

describe('F17 §8 settlement account', () => {
  it('a cash side settles through cash_account_id', () => {
    expect(settlementAccount('cash:4')).toEqual({ cash_account_id: 4 });
  });
  it('a bank side settles through bank_account_id', () => {
    expect(settlementAccount('bank:9')).toEqual({ bank_account_id: 9 });
  });
  it('no side means no account', () => {
    expect(settlementAccount('')).toBeNull();
  });
});

describe('F17-FR-002 tax codes', () => {
  it('only standard, zero-rated and levy kinds carry a rate', () => {
    expect(kindTakesRate('STANDARD')).toBe(true);
    expect(kindTakesRate('ZERO_RATED')).toBe(true);
    expect(kindTakesRate('TURNOVER_LEVY')).toBe(true);
    expect(kindTakesRate('EXEMPT')).toBe(false);
    expect(kindTakesRate('OUT_OF_SCOPE')).toBe(false);
  });
  it('a new code needs a code of up to 12 characters, a known kind and a name', () => {
    const f = { ...emptyTaxCodeForm(), code: 'VAT2', name: 'VAT 18' };
    expect(checkTaxCodeForm(f, true)).toBeNull();
    expect(checkTaxCodeForm({ ...f, code: '' }, true)).toBe('tax.error.code');
    expect(checkTaxCodeForm({ ...f, code: 'X'.repeat(13) }, true)).toBe('tax.error.code');
    expect(checkTaxCodeForm({ ...f, kind: 'SOMETHING' }, true)).toBe('tax.error.kind');
    expect(checkTaxCodeForm({ ...f, name: ' ' }, true)).toBe('tax.error.name');
  });
  it('an edit does not check the code or the kind, which are fixed', () => {
    expect(checkTaxCodeForm({ ...emptyTaxCodeForm(), name: 'VAT', code: '' }, false)).toBeNull();
  });
});

describe('F17-FR-001/003 settings', () => {
  it('price basis and invoice mode take only the known words', () => {
    expect(settingsValid('INCLUSIVE', 'ON_REQUEST')).toBe(true);
    expect(settingsValid('EXCLUSIVE', 'ALL')).toBe(true);
    expect(settingsValid('MIXED', 'ALL')).toBe(false);
    expect(settingsValid('INCLUSIVE', 'SOMETIMES')).toBe(false);
  });
});
