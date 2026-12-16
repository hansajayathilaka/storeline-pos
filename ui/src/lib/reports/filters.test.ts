// The F18 filter panels: which fields each report draws, so the viewer shows the filters the spec names.
import { describe, expect, it } from 'vitest';
import { filterFields } from './filters';

function kinds(id: string): string[] {
  return filterFields(id).map((f) =>
    f.kind === 'select' || f.kind === 'text' || f.kind === 'date' || f.kind === 'number'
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

  it('returns no fields for a report the viewer does not run', () => {
    expect(filterFields('trial_balance')).toEqual([]);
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
