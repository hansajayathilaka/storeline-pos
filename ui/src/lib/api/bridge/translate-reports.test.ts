// The bridge's F18 report translation: the filters it sends and the report ids it accepts. Only fields the
// backend takes are sent, blank text filters are dropped, and an unknown report id is refused.
import { describe, expect, it } from 'vitest';
import { filtersToBackend, reportIdToBackend } from './translate-reports';
import type { ReportId } from '../contract/reports';

describe('report filters to the backend', () => {
  it('sends the batch A filters and drops the blank text ones', () => {
    expect(
      filtersToBackend({
        from: '2026-12-01',
        to: '2026-12-15',
        make_id: 3,
        vehicle_model_id: 9,
        supplier_id: 4,
        category: '  Brakes ',
        reason: 'WRONG_PART',
        doc_status: 'ISSUED',
        insurer: ' Ceylinco ',
        query: '   ',
      }),
    ).toEqual({
      from: '2026-12-01',
      to: '2026-12-15',
      make_id: 3,
      vehicle_model_id: 9,
      supplier_id: 4,
      category: 'Brakes',
      reason: 'WRONG_PART',
      doc_status: 'ISSUED',
      insurer: 'Ceylinco',
    });
  });

  it('leaves out an empty reason and an empty status', () => {
    expect(filtersToBackend({ reason: '', doc_status: '' })).toEqual({});
  });
});

describe('report ids to the backend', () => {
  it('accepts every served report and refuses an unknown one', () => {
    const served: ReportId[] = [
      'sales_by_item',
      'sales_by_salesperson',
      'gross_profit_by_invoice',
      'quotations',
      'insurance_bills',
      'purchases_by_category',
      'purchase_returns',
      'price_change',
    ];
    for (const id of served) expect(reportIdToBackend(id)).toBe(id);
    expect(() => reportIdToBackend('trial_balance' as ReportId)).toThrow();
  });
});
