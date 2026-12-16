// The F18 filter panels: which fields each report draws, so the viewer shows the filters the spec names.
import { describe, expect, it } from 'vitest';
import { filterFields, firstMonthBack, shiftYears } from './filters';

function kinds(id: string): string[] {
  return filterFields(id).map((f) =>
    f.kind === 'select' ||
    f.kind === 'text' ||
    f.kind === 'date' ||
    f.kind === 'number' ||
    f.kind === 'money'
      ? `${f.kind}:${f.key}`
      : f.kind,
  );
}

describe('F18 filter panels', () => {
  it('gives the sales by item report the period, category, make, vehicle model and supplier', () => {
    expect(kinds('sales_by_item')).toEqual([
      'period',
      'select:category',
      'select:make_id',
      'select:vehicle_model_id',
      'select:supplier_id',
    ]);
  });

  it('gives the purchasing reports a period and a supplier', () => {
    for (const id of ['grn_register', 'purchases_by_supplier', 'purchase_returns']) {
      expect(kinds(id), id).toEqual(['period', 'select:supplier_id']);
    }
  });

  it('gives the insurance bills a salesperson, a status and an insurer', () => {
    expect(kinds('insurance_bills')).toEqual([
      'period',
      'select:salesperson_user_id',
      'choice',
      'text:insurer',
    ]);
  });

  it('keeps the single-date reports on one date field', () => {
    expect(kinds('daily_sales_summary')).toEqual(['date:date', 'select:user_id']);
    expect(kinds('receivables_ageing')).toEqual(['date:as_of']);
  });

  it('returns no fields for a report with no filters (backup history, import report, integrity check)', () => {
    for (const id of ['backup_history', 'import_report', 'integrity_check_report']) {
      expect(filterFields(id), id).toEqual([]);
    }
  });

  it('f18_ac_010_gives_the_ledger_and_the_books_an_account_picker_and_a_period', () => {
    expect(kinds('account_ledger')).toEqual(['select:account_id', 'period']);
    expect(kinds('cash_book')).toEqual(['select:account_id', 'period']);
    expect(kinds('bank_book')).toEqual(['select:account_id', 'period']);
    expect(kinds('day_book')).toEqual(['period']);
  });

  it('f18_ac_010_gives_the_bank_reconciliation_its_account_as_of_date_and_statement_balance', () => {
    expect(kinds('bank_reconciliation_report')).toEqual([
      'select:account_id',
      'date:as_of',
      'money:statement_balance',
    ]);
    const picker = filterFields('bank_reconciliation_report')[0];
    expect(picker?.kind === 'select' && picker.optionsKey).toBe('bank_accounts');
  });

  it('f18_ac_010_gives_the_profit_and_loss_a_comparison_period_and_the_monthly_report_a_first_month', () => {
    expect(kinds('profit_and_loss')).toEqual(['period', 'compare']);
    expect(kinds('monthly_comparison')).toEqual(['date:from']);
    expect(kinds('balance_sheet')).toEqual(['date:as_of']);
  });

  it('f18_ac_010_gives_the_tax_reports_a_period', () => {
    for (const id of [
      'tax_output',
      'tax_input',
      'tax_summary',
      'trial_balance',
      'profit_and_loss',
    ]) {
      expect(kinds(id)[0], id).toBe('period');
    }
  });

  it('f18_ac_010_gives_the_audit_log_its_period_and_the_user_action_and_entity_filters', () => {
    expect(kinds('audit_log')).toEqual([
      'period',
      'text:query',
      'text:user_code',
      'text:action',
      'text:entity',
    ]);
  });

  it('f18_ac_010_opens_the_monthly_report_on_the_first_of_the_month_eleven_months_back', () => {
    expect(firstMonthBack('2026-12-16', 11)).toBe('2026-01-01');
    expect(firstMonthBack('2026-03-01', 11)).toBe('2025-04-01');
  });

  it('f18_ac_010_opens_a_comparison_on_the_same_period_a_year_earlier', () => {
    expect(shiftYears('2026-12-16', -1)).toBe('2025-12-16');
    expect(shiftYears('2028-02-29', -1)).toBe('2027-02-28');
  });

  it('gives the sales velocity report its cover factor and the to-order switch', () => {
    expect(kinds('sales_velocity')).toEqual([
      'period',
      'select:category',
      'select:make_id',
      'select:vehicle_model_id',
      'select:supplier_id',
      'number:cover_factor',
      'toggle',
    ]);
  });

  it('gives slow-moving stock its day count and the stock balance its bin filter', () => {
    expect(kinds('slow_moving_stock')).toEqual(['date:as_of', 'number:days']);
    expect(kinds('stock_balance')).toEqual([
      'date:as_of',
      'select:category',
      'select:make_id',
      'text:bin_location',
    ]);
  });

  it('gives the cheque registers their state choices', () => {
    const pdc = filterFields('postdated_cheques_register').find((f) => f.kind === 'choice');
    expect(pdc?.kind === 'choice' && pdc.choices.map((c) => c.value)).toEqual([
      'ALL',
      'DUE_TODAY',
      'OVERDUE',
      'NEXT_7_DAYS',
    ]);
    expect(kinds('issued_cheques')).toContain('choice');
  });

  it('gives commission statements a mechanic select', () => {
    expect(kinds('commission_statement')).toEqual(['select:mechanic_id', 'period']);
  });
});
