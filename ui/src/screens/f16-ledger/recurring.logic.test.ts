import { describe, expect, it } from 'vitest';
import type { RecurringTemplate } from '../../lib/api/contract/recurring';
import {
  canDecide,
  checkForm,
  emptyForm,
  formFrom,
  linesTotal,
  skipReason,
  toInput,
  type TemplateForm,
} from './recurring.logic';

function filled(): TemplateForm {
  return {
    ...emptyForm('2026-04'),
    code: 'rent',
    name: ' Shop rent ',
    accountId: 7,
    payee: '  Landlord ',
    day: 5,
    lines: [{ accountId: 31, description: ' Monthly rent ', amount: 2_500_000 }],
  };
}

/** F16-FR-024: a complete form passes the checks and is sent trimmed, in cents, with the bank account. */
describe('recurring template form', () => {
  it('f16_fr_024_a_complete_form_passes_and_is_sent_trimmed_in_cents', () => {
    const f = filled();
    expect(checkForm(f)).toBeNull();
    expect(toInput(f)).toEqual({
      code: 'RENT',
      name: 'Shop rent',
      kind: 'PAYMENT',
      method: 'BANK_TRANSFER',
      cash_account_id: undefined,
      bank_account_id: 7,
      payee: 'Landlord',
      day_of_month: 5,
      start_period: '2026-04',
      end_period: undefined,
      is_active: true,
      lines: [{ account_id: 31, description: 'Monthly rent', amount: 2_500_000 }],
    });
  });

  it('f16_fr_024_each_check_names_its_own_problem', () => {
    expect(checkForm({ ...filled(), code: 'rent 1' })).toBe('recurring.error.code');
    expect(checkForm({ ...filled(), name: '  ' })).toBe('recurring.error.name');
    expect(checkForm({ ...filled(), accountId: '' })).toBe('recurring.error.account');
    expect(checkForm({ ...filled(), day: 29 })).toBe('recurring.error.day');
    expect(checkForm({ ...filled(), startPeriod: '2026-4' })).toBe('recurring.error.period');
    expect(checkForm({ ...filled(), endPeriod: '2026-03' })).toBe('recurring.error.endPeriod');
    expect(checkForm({ ...filled(), lines: [] })).toBe('recurring.error.lines');
    expect(checkForm({ ...filled(), lines: [{ accountId: 31, description: '', amount: 0 }] })).toBe(
      'recurring.error.lines',
    );
  });

  it('f16_fr_024_a_cash_template_sends_the_cash_account_and_an_end_month', () => {
    const input = toInput({ ...filled(), method: 'CASH', accountId: 3, endPeriod: '2027-03' });
    expect(input.cash_account_id).toBe(3);
    expect(input.bank_account_id).toBeUndefined();
    expect(input.end_period).toBe('2027-03');
  });

  it('f16_fr_024_an_edit_loads_the_stored_template_back_into_the_form', () => {
    const stored: RecurringTemplate = {
      id: 9,
      code: 'SAL',
      name: 'Salaries',
      kind: 'PAYMENT',
      method: 'CASH',
      cash_account_id: 2,
      payee: undefined,
      day_of_month: 25,
      start_period: '2026-01',
      is_active: true,
      row_version: 3,
      lines: [
        {
          line_no: 1,
          account_id: 60,
          account_code: '6000',
          account_name: 'Salaries',
          amount: 4_000_000,
        },
      ],
      total: 4_000_000,
    };
    const f = formFrom(stored);
    expect(f.accountId).toBe(2);
    expect(f.payee).toBe('');
    expect(f.lines[0]).toEqual({ accountId: 60, description: '', amount: 4_000_000 });
    expect(linesTotal(f.lines)).toBe(4_000_000);
  });
});

/** F16-BR-012: a month is decided once; a skip needs a reason of 3 to 200 characters. */
describe('recurring due months', () => {
  it('f16_br_012_only_a_draft_can_be_posted_or_skipped', () => {
    expect(canDecide({ status: 'DRAFT' })).toBe(true);
    expect(canDecide({ status: 'POSTED' })).toBe(false);
    expect(canDecide({ status: 'SKIPPED' })).toBe(false);
  });

  it('f16_br_012_a_skip_reason_is_trimmed_and_bounded', () => {
    expect(skipReason('  no ')).toBeNull();
    expect(skipReason(' Landlord waived ')).toBe('Landlord waived');
    expect(skipReason('x'.repeat(201))).toBeNull();
  });
});
