// BridgeTransport tests for F18 reports and the dashboard (slice 5). A report run, export and print read
// the same backend report, so the screen, the file and the printout carry the same figures. The bridge
// sends only the filters the backend takes, refuses a report the backend does not serve without sending
// anything, and builds the dashboard tiles from the backend figures and the user's recent invoices.
import { describe, expect, it } from 'vitest';
import type {
  ReportExportResult,
  ReportFilters,
  ReportId,
  ReportResult,
} from '../contract/reports';
import type { PrintPreviewResult } from '../contract/documents';
import type { DashboardData } from '../contract/dashboard';
import type { ReportPreset } from '../contract/reports';
import type { BackendResponse } from './backend';
import { BridgeTransport } from './BridgeTransport';
import { reportIdToBackend } from './translate-reports';
import { FakeBackend, backendSalesInvoice, backendSalesSummary, backendSession } from './testing';

const NEW_ID = 'req-report-1';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => NEW_ID);
}

type BReport = BackendResponse<'report_run'>;

function backendReport(over: Partial<BReport> = {}): BReport {
  return {
    total_rows: 0,
    report_id: 'invoice_register',
    title_key: 'rep.name.invoice_register',
    generated_at: '2026-12-16T09:30:00',
    filters: [{ label_key: 'report.filter.from', value: '2026-12-01' }],
    options: {
      user: [
        { value: 3, label: 'Nimal' },
        { value: 4, label: 'Kamal' },
      ],
    },
    columns: [
      { key: 'number', label_key: 'report.col.number', label: 'Number', type: 'mono' },
      { key: 'net', label_key: 'report.col.net', label: 'Net', type: 'money' },
    ],
    rows: [
      {
        key: 'INV-000042',
        cells: { number: 'INV-000042', net: 45000 },
        drill: { screen: 'sales.invoice.view', params: { id: 42, note: null } },
      },
    ],
    totals: { net: 45000 },
    can_export: true,
    ...over,
  };
}

describe('report_run', () => {
  it('f18_ac_003_a_run_sends_the_filters_the_backend_takes and maps the result the viewer shows', async () => {
    const backend = new FakeBackend().on('report_run', () => backendReport());
    const filters: ReportFilters = {
      from: '2026-12-01',
      to: '2026-12-16',
      status: 'POSTED',
      query: '  bike ',
      make: 'Bajaj',
      user_id: 3,
    } as ReportFilters;

    const res = await bridge(backend).call<unknown, ReportResult>('report_run', {
      report_id: 'invoice_register',
      filters,
    });

    expect(backend.requestsFor('report_run')).toEqual([
      {
        report_id: 'invoice_register',
        filters: {
          from: '2026-12-01',
          to: '2026-12-16',
          status: 'POSTED',
          query: 'bike',
          user_id: 3,
        },
      },
    ]);
    expect(res.rows[0]?.cells.number).toBe('INV-000042');
    expect(res.rows[0]?.drill).toEqual({ screen: 'sales.invoice.view', params: { id: 42 } });
    expect(res.totals).toEqual({ net: 45000 });
    expect(res.options.user).toEqual([
      { value: 3, label: 'Nimal' },
      { value: 4, label: 'Kamal' },
    ]);
    expect(res.can_export).toBe(true);
  });

  it('f18_ac_010_sends_the_account_comparison_statement_and_audit_filters_the_accounts_reports_take', async () => {
    const backend = new FakeBackend().on('report_run', () =>
      backendReport({ report_id: 'bank_reconciliation_report' }),
    );
    const filters: ReportFilters = {
      account_id: 7,
      as_of: '2026-12-16',
      statement_balance: -5000,
      compare_from: '2025-12-01',
      compare_to: '2025-12-16',
      user_code: '  ADM ',
      action: 'sales_invoice.',
      entity: '',
    };

    await bridge(backend).call<unknown, ReportResult>('report_run', {
      report_id: 'bank_reconciliation_report',
      filters,
    });

    expect(backend.requestsFor('report_run')).toEqual([
      {
        report_id: 'bank_reconciliation_report',
        filters: {
          account_id: 7,
          as_of: '2026-12-16',
          statement_balance: -5000,
          compare_from: '2025-12-01',
          compare_to: '2025-12-16',
          user_code: 'ADM',
          action: 'sales_invoice.',
        },
      },
    ]);
  });

  it('f18_ac_009_the_bridge_knows_every_served_report_by_its_title', () => {
    for (const id of ['trial_balance', 'bank_reconciliation_report', 'integrity_check_report']) {
      expect(() => reportIdToBackend(id as ReportId)).not.toThrow();
    }
  });

  it('f18_ac_003_a_report_the_backend_does_not_serve_is_refused_and_nothing_is_sent', async () => {
    const backend = new FakeBackend();
    await expect(
      bridge(backend).call('report_run', { report_id: 'future_report' as ReportId, filters: {} }),
    ).rejects.toMatchObject({ code: 'NOT_FOUND' });
    expect(backend.sent()).toEqual([]);
  });
});

describe('report_export', () => {
  it('f18_ac_003_export_passes_the_format and returns the file as the backend built it', async () => {
    const csv: ReportExportResult = {
      report_id: 'invoice_register',
      format: 'CSV',
      filename: 'invoice_register.csv',
      mime: 'text/csv',
      encoding: 'TEXT',
      content: 'Number,Net\r\nINV-000042,450.00\r\n',
      row_count: 1,
    };
    const backend = new FakeBackend().on('report_export', () => csv);

    const res = await bridge(backend).call<unknown, ReportExportResult>('report_export', {
      report_id: 'invoice_register',
      filters: { from: '2026-12-01' },
      format: 'CSV',
    });

    expect(backend.requestsFor('report_export')).toEqual([
      { report_id: 'invoice_register', filters: { from: '2026-12-01' }, format: 'CSV' },
    ]);
    expect(res).toEqual(csv);
  });

  it('f18_ac_003_an_xlsx_export_comes_back_as_base64_bytes_the_viewer_decodes', async () => {
    const backend = new FakeBackend().on('report_export', () => ({
      report_id: 'stock_valuation',
      format: 'XLSX',
      filename: 'stock_valuation.xlsx',
      mime: 'application/vnd.openxmlformats-officedocument.spreadsheetml.sheet',
      encoding: 'BASE64',
      content: 'UEsDBBQAAAAI',
      row_count: 4,
    }));

    const res = await bridge(backend).call<unknown, ReportExportResult>('report_export', {
      report_id: 'stock_valuation',
      filters: {},
      format: 'XLSX',
    });

    expect(res.encoding).toBe('BASE64');
    expect(res.content.startsWith('UEsDBBQ')).toBe(true);
  });
});

describe('report_print', () => {
  it('f18_fr_003_print_is_a_text_preview_of_the_report_in_the_chosen_kind', async () => {
    const backend = new FakeBackend().on('report_print', () => ({
      report_id: 'daily_sales_summary',
      format: 'TEXT',
      content: 'DAILY SALES SUMMARY\nNet sales  450.00\n',
      pages: 1,
      width: 48,
    }));

    const res = await bridge(backend).call<unknown, PrintPreviewResult>('report_print', {
      report_id: 'daily_sales_summary',
      filters: { date: '2026-12-16' },
      kind: 'THERMAL',
    });

    expect(backend.requestsFor('report_print')).toEqual([
      { report_id: 'daily_sales_summary', filters: { date: '2026-12-16' }, kind: 'THERMAL' },
    ]);
    expect(res).toEqual({
      doc_type: 'REPORT',
      doc_id: 0,
      doc_no: '',
      kind: 'THERMAL',
      columns: 48,
      title: 'Daily sales summary',
      copy_label: null,
      lines: ['DAILY SALES SUMMARY', 'Net sales  450.00'],
      prototype: false,
    });
  });

  it('a print defaults to dot-matrix when the screen names no kind', async () => {
    const backend = new FakeBackend().on('report_print', () => ({
      report_id: 'stock_valuation',
      format: 'TEXT',
      content: 'STOCK VALUATION\n',
      pages: 1,
      width: 136,
    }));

    const res = await bridge(backend).call<unknown, PrintPreviewResult>('report_print', {
      report_id: 'stock_valuation',
      filters: {},
    });

    expect(backend.requestsFor('report_print')).toEqual([
      { report_id: 'stock_valuation', filters: {}, kind: 'DOT_MATRIX' },
    ]);
    expect(res.kind).toBe('DOT_MATRIX');
  });
});

describe('report presets', () => {
  const preset: ReportPreset = {
    id: 5,
    user_id: 1,
    report_id: 'invoice_register',
    name: 'December',
    filters: { from: '2026-12-01' },
  };

  it('f18_fr_005_the_list_is_the_signed_in_users_presets', async () => {
    const backend = new FakeBackend().on('report_presets_list', () => ({ presets: [preset] }));
    const res = await bridge(backend).call<unknown, ReportPreset[]>('report_presets_list', {});
    expect(res).toEqual([preset]);
  });

  it('f18_fr_005_a_save_carries_a_request_id so a retry is safe', async () => {
    const backend = new FakeBackend().on('report_presets_save', () => preset);
    const res = await bridge(backend).call<unknown, ReportPreset>('report_presets_save', {
      report_id: 'invoice_register',
      name: 'December',
      filters: { from: '2026-12-01', make: 'Bajaj' },
    });

    expect(backend.requestsFor('report_presets_save')).toEqual([
      {
        client_request_id: NEW_ID,
        report_id: 'invoice_register',
        name: 'December',
        filters: { from: '2026-12-01' },
      },
    ]);
    expect(res).toEqual(preset);
  });
});

describe('dashboard_get', () => {
  function dashboard(): BackendResponse<'dashboard_get'> {
    return {
      business_date: '2026-12-16',
      tiles: [
        {
          key: 'sales_today',
          kind: 'money',
          value: 120000,
          secondary: 30000,
          tone: 'normal',
        },
        { key: 'low_stock', kind: 'count', value: 2, tone: 'warning' },
        {
          key: 'last_backup',
          kind: 'datetime',
          value: 0,
          text: '2026-12-15T22:00:00',
          tone: 'normal',
        },
      ],
    };
  }

  it('f18_fr_007_tiles_carry_the_backend_figures and text tiles carry their text', async () => {
    const backend = new FakeBackend()
      .on('auth_session', () => backendSession({ permissions: ['reports.sales'] }))
      .on('dashboard_get', () => dashboard())
      .on('sales_invoice_search', () => ({ rows: [] }));

    const res = await bridge(backend).call<unknown, DashboardData>('dashboard_get', {});

    expect(res.business_date).toBe('2026-12-16');
    expect(res.tiles.find((t) => t.key === 'sales_today')).toEqual({
      key: 'sales_today',
      kind: 'money',
      value: 120000,
      secondary: 30000,
      tone: 'normal',
    });
    expect(res.tiles.find((t) => t.key === 'low_stock')?.value).toBe(2);
    expect(res.tiles.find((t) => t.key === 'last_backup')?.value).toBe('2026-12-15T22:00:00');
  });

  it('f18_fr_004_a_user_without_reports_sales_sees_only_the_invoices_they_sold', async () => {
    const backend = new FakeBackend()
      .on('auth_session', () =>
        backendSession({
          user: { id: 9, code: 'CASH', full_name: 'Cashier', roles: ['CASHIER'] },
          permissions: ['sales.invoice.create'],
        }),
      )
      .on('dashboard_get', () => dashboard())
      .on('sales_invoice_search', () => ({
        rows: [
          backendSalesSummary({ id: 41, number: 'INV-000041', status: 'POSTED' }),
          backendSalesSummary({ id: 42, number: 'INV-000042', status: 'POSTED' }),
        ],
      }))
      .on('sales_invoice_get', (req) =>
        backendSalesInvoice({
          id: req.invoice_id,
          status: 'POSTED',
          number: `INV-00004${req.invoice_id - 40}`,
          salesperson_user_id: req.invoice_id === 41 ? 9 : 2,
        }),
      );

    const res = await bridge(backend).call<unknown, DashboardData>('dashboard_get', {});

    expect(backend.requestsFor('sales_invoice_search')).toEqual([{ status: 'POSTED', limit: 5 }]);
    expect(res.recent_invoices.map((i) => i.id)).toEqual([41]);
  });

  it('f18_fr_004_recent_invoices_are_not_read_without_a_sales_permission', async () => {
    const backend = new FakeBackend()
      .on('auth_session', () => backendSession({ permissions: ['stock.view'] }))
      .on('dashboard_get', () => dashboard());

    const res = await bridge(backend).call<unknown, DashboardData>('dashboard_get', {});

    expect(backend.sent()).not.toContain('sales_invoice_search');
    expect(res.recent_invoices).toEqual([]);
  });
});
