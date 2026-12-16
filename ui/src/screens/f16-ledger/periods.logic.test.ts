// Helpers of the periods and year-end screen (F16-FR-040..042). The backend decides every rule;
// these tests cover which actions the screen offers, when the wizard may close, and the messages.
import { describe, expect, it } from 'vitest';
import type { FiscalYear, GlPeriod, YearClosePreview } from '../../lib/api/contract/ledger';
import { ApiFault } from '../../lib/api/transport';
import {
  canClosePeriod,
  canReopenPeriod,
  canStartYearClose,
  clampCursor,
  closedCount,
  orderedChecks,
  periodsErrorKey,
  refusedWarnings,
  reopenReasonIsValid,
  startYearIsValid,
  warningText,
  yearCloseReady,
} from './periods.logic';

const ALL = { view: true, close: true, reopen: true, setup: true, yearClose: true };
const NONE = { view: true, close: false, reopen: false, setup: false, yearClose: false };

function period(status: string, no = 1): GlPeriod {
  return {
    id: no,
    fiscal_year_id: 1,
    period_no: no,
    start_date: '2026-04-01',
    end_date: '2026-04-30',
    status,
    closed_at: null,
    reopened_at: null,
    reopen_reason: null,
  } as unknown as GlPeriod;
}

function year(status: string, periods: GlPeriod[] = []): FiscalYear {
  return {
    id: 1,
    name: '2026/27',
    start_date: '2026-04-01',
    end_date: '2027-03-31',
    status,
    periods,
  } as unknown as FiscalYear;
}

function preview(over: Partial<YearClosePreview> = {}): YearClosePreview {
  return {
    fiscal_year: year('OPEN'),
    checks: [
      { key: 'PERIODS_OPEN', passed: true, message: '' },
      { key: 'PRIOR_YEAR_OPEN', passed: true, message: '' },
      { key: 'UNBALANCED_ENTRIES', passed: true, message: '' },
      { key: 'DRAFT_DOCUMENTS', passed: true, message: '' },
      { key: 'ACCOUNT_MISSING', passed: true, message: '' },
      { key: 'YEAR_LOCKED', passed: true, message: '' },
    ],
    warnings: [],
    net_profit: 60000,
    drawings_to_capital: 0,
    closing_line_count: 3,
    can_close: true,
    ...over,
  } as YearClosePreview;
}

describe('periods helpers', () => {
  it('f16_fr_041_a_period_closes_only_while_open_and_its_year_is_open', () => {
    expect(canClosePeriod(period('OPEN'), year('OPEN'), ALL)).toBe(true);
    expect(canClosePeriod(period('CLOSED'), year('OPEN'), ALL)).toBe(false);
    expect(canClosePeriod(period('OPEN'), year('LOCKED'), ALL)).toBe(false);
    expect(canClosePeriod(period('OPEN'), year('OPEN'), NONE)).toBe(false);
  });

  it('f16_fr_041_reopen_is_owner_only_and_never_in_a_locked_year', () => {
    expect(canReopenPeriod(period('CLOSED'), year('OPEN'), ALL)).toBe(true);
    expect(canReopenPeriod(period('CLOSED'), year('LOCKED'), ALL)).toBe(false);
    expect(canReopenPeriod(period('OPEN'), year('OPEN'), ALL)).toBe(false);
    expect(canReopenPeriod(period('CLOSED'), year('OPEN'), { ...ALL, reopen: false })).toBe(false);
  });

  it('f16_fr_042_year_close_is_offered_only_for_an_open_year_with_permission', () => {
    expect(canStartYearClose(year('OPEN'), ALL)).toBe(true);
    expect(canStartYearClose(year('LOCKED'), ALL)).toBe(false);
    expect(canStartYearClose(year('OPEN'), { ...ALL, yearClose: false })).toBe(false);
  });

  it('f16_fr_042_wizard_closes_only_when_checks_pass_warnings_are_acknowledged_and_the_name_matches', () => {
    expect(yearCloseReady(preview(), new Set(), '2026/27', '2026/27')).toBe(true);
    expect(yearCloseReady(preview(), new Set(), '2026/2027', '2026/27')).toBe(false);
    expect(yearCloseReady(preview({ can_close: false }), new Set(), '2026/27', '2026/27')).toBe(
      false,
    );
    const withWarning = preview({
      warnings: [
        { code: 'BANK_NOT_RECONCILED', key: 'BANK_NOT_RECONCILED:1100', message: '', details: {} },
      ],
    });
    expect(yearCloseReady(withWarning, new Set(), '2026/27', '2026/27')).toBe(false);
    expect(
      yearCloseReady(withWarning, new Set(['BANK_NOT_RECONCILED:1100']), '2026/27', '2026/27'),
    ).toBe(true);
  });

  it('f16_fr_042_checklist_keeps_the_order_and_treats_a_missing_check_as_not_passed', () => {
    const p = preview({ checks: [{ key: 'PERIODS_OPEN', passed: false, message: '' }] });
    const rows = orderedChecks(p);
    expect(rows[0]).toEqual({
      key: 'PERIODS_OPEN',
      labelKey: 'ledger.periods.check.periodsOpen',
      passed: false,
    });
    expect(rows.find((r) => r.key === 'UNBALANCED_ENTRIES')?.passed).toBe(false);
    expect(rows).toHaveLength(6);
  });

  it('f16_fr_041_refusal_reasons_map_to_messages', () => {
    const refusal = (reason: string) =>
      new ApiFault({ code: 'CONFLICT', message: 'x', details: { reason } });
    expect(periodsErrorKey(refusal('YEAR_LOCKED'))).toBe('ledger.periods.error.yearLocked');
    expect(periodsErrorKey(refusal('PERIODS_OPEN'))).toBe('ledger.periods.error.periodsOpen');
    expect(periodsErrorKey(refusal('PRIOR_YEAR_OPEN'))).toBe('ledger.periods.error.priorYearOpen');
    expect(periodsErrorKey(refusal('SOMETHING_ELSE'))).toBeNull();
    expect(periodsErrorKey(new ApiFault({ code: 'FORBIDDEN', message: 'no' }))).toBe(
      'ledger.error.permission',
    );
    expect(periodsErrorKey(new Error('plain'))).toBeNull();
  });

  it('f16_fr_041_a_close_refused_for_warnings_lists_them_for_acknowledgement', () => {
    const warning = {
      code: 'BANK_NOT_RECONCILED',
      key: 'BANK_NOT_RECONCILED:1100',
      message: '',
      details: {},
    };
    const e = new ApiFault({
      code: 'VALIDATION',
      message: 'Please acknowledge',
      details: { warnings: [warning] },
    });
    expect(refusedWarnings(e)).toEqual([warning]);
    expect(refusedWarnings(new ApiFault({ code: 'VALIDATION', message: 'x' }))).toEqual([]);
    expect(periodsErrorKey(e)).toBe('ledger.periods.error.acknowledge');
    expect(warningText(warning)).toEqual({
      key: 'ledger.periods.warn.bankNotReconciled',
      params: { code: '1100' },
    });
  });

  it('f16_fr_040_form_inputs_follow_the_backend_rules', () => {
    expect(reopenReasonIsValid(' ab ')).toBe(false);
    expect(reopenReasonIsValid('abc')).toBe(true);
    expect(startYearIsValid(2026)).toBe(true);
    expect(startYearIsValid(1999)).toBe(false);
    expect(startYearIsValid(2026.5)).toBe(false);
    expect(clampCursor(5, 3)).toBe(2);
    expect(clampCursor(-1, 3)).toBe(0);
    expect(clampCursor(0, 0)).toBe(0);
    expect(closedCount(year('OPEN', [period('CLOSED', 1), period('OPEN', 2)]))).toBe(1);
  });
});
