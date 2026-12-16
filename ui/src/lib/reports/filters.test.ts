// The F18 filter panels: which fields each report draws, so the viewer shows the filters the spec names.
import { describe, expect, it } from 'vitest';
import { filterFields } from './filters';

function kinds(id: string): string[] {
  return filterFields(id).map((f) =>
    f.kind === 'select' || f.kind === 'text' || f.kind === 'date' ? `${f.kind}:${f.key}` : f.kind,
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
});
