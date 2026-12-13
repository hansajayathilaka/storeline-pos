import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type {
  CompanyProfile,
  NumberSeries,
  ReportExportResult,
  ReportResult,
  Role,
  Session,
  SettingDef,
  User,
} from '../types';
import { MockTransport } from './MockTransport';

function mock(): MockTransport {
  return new MockTransport({ latency: 'zero', persist: false, today: '2026-12-12' });
}

async function login(m: MockTransport, code: string, pin: string): Promise<Session> {
  const s = await m.call<unknown, Session>('auth_login', { user_code: code, secret: pin });
  m.setToken(s.token);
  return s;
}

async function rejection(
  p: Promise<unknown>,
): Promise<{ code: string; message: string; details?: Record<string, unknown> }> {
  try {
    await p;
  } catch (e) {
    if (isApiError(e)) return e;
    throw e;
  }
  throw new Error('expected rejection');
}

describe('slice 5 reports and administration', () => {
  it('report_run returns an invoice register the viewer can draw', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const result = await m.call<unknown, ReportResult>('report_run', {
      report_id: 'invoice_register',
      filters: {},
    });
    expect(result.report_id).toBe('invoice_register');
    expect(result.columns.map((c) => c.key)).toContain('net');
    expect(result.rows.length).toBeGreaterThan(0);
    expect(result.can_export).toBe(true);
    expect(result.rows[0]?.drill?.screen).toBe('sales.invoice.view');
  });

  it('daily sales falls back to the cashier own day and refuses other reports', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const own = await m.call<unknown, ReportResult>('report_run', {
      report_id: 'daily_sales_summary',
      filters: {},
    });
    expect(own.rows.map((r) => r.cells['metric'])).toContain('report.metric.cashSales');
    expect(own.can_export).toBe(false);
    expect(
      (await rejection(m.call('report_run', { report_id: 'invoice_register', filters: {} }))).code,
    ).toBe('FORBIDDEN');
  });

  it('f02_ac_002_number_series_cannot_go_back_below_last_used', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const series = await m.call<unknown, NumberSeries[]>('number_series_list', {});
    const invoice = series.find((s) => s.doc_type === 'INVOICE');
    if (!invoice) throw new Error('invoice series');
    expect(
      (
        await rejection(
          m.call('number_series_update', {
            doc_type: 'INVOICE',
            prefix: 'INV-',
            next_number: invoice.last_used,
            padding: 6,
            yearly_reset: false,
          }),
        )
      ).code,
    ).toBe('VALIDATION');
    const ok = await m.call<unknown, NumberSeries>('number_series_update', {
      doc_type: 'INVOICE',
      prefix: 'INV-',
      next_number: invoice.last_used + 10,
      padding: 6,
      yearly_reset: false,
    });
    expect(ok.next_number).toBe(invoice.last_used + 10);
  });

  it('f01_br_003_the_last_owner_cannot_be_deactivated', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const users = await m.call<unknown, User[]>('users_list', {});
    const owner = users.find((u) => u.role_codes.includes('OWNER'));
    if (!owner) throw new Error('owner');
    expect((await rejection(m.call('users_deactivate', { id: owner.id }))).code).toBe('LAST_OWNER');
    const created = await m.call<unknown, User>('users_create', {
      code: 'NEW1',
      full_name: 'New Person',
      role_codes: ['CASHIER'],
      secret: '9876',
    });
    expect(created.is_active).toBe(true);
  });

  it('settings_update validates types, and company_update is audited', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const settings = await m.call<unknown, SettingDef[]>('settings_get_all', {});
    expect(settings.some((s) => s.key === 'labels.price_code_key')).toBe(true);
    expect(
      (
        await rejection(
          m.call('settings_update', {
            values: [{ key: 'stock.negative_policy', value: 'SOMETIMES' }],
          }),
        )
      ).code,
    ).toBe('VALIDATION');
    const updated = await m.call<unknown, SettingDef[]>('settings_update', {
      values: [{ key: 'sales.copies_cash', value: 3 }],
    });
    expect(updated.find((s) => s.key === 'sales.copies_cash')?.value).toBe(3);

    const company = await m.call<unknown, CompanyProfile>('company_update', {
      business_name: 'Sumudu Motor Spares',
      proprietor: 'W. A. Sumudu Perera',
      address1: 'No. 45, Dambulla Road',
      address2: 'Kurunegala',
      address3: '',
      phone1: '037 222 0145',
      phone2: '071 555 0145',
      email: 'sales@sumudumotors.example',
      registration_no: 'WC/KU/1234',
      tax_registration_no: '',
      tagline: 'Dealers of Motorcycle & Three-Wheeler Parts',
      document_footer: 'Thank you!',
    });
    expect(company.document_footer).toBe('Thank you!');
    const preview = await m.call<unknown, { lines: string[] }>('print_preview', {
      doc_type: 'SALES_INVOICE',
      doc_id: 1,
    });
    expect(preview.lines.some((l) => l.includes('Thank you!'))).toBe(true);
  });

  it('roles_update rejects unknown permissions and exports reports', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const roles = await m.call<unknown, Role[]>('roles_list', {});
    const cashier = roles.find((r) => r.code === 'CASHIER');
    if (!cashier) throw new Error('cashier');
    expect(
      (
        await rejection(
          m.call('roles_update', {
            code: 'CASHIER',
            permissions: [...cashier.permissions, 'not.a.permission'],
          }),
        )
      ).code,
    ).toBe('VALIDATION');

    const csv = await m.call<unknown, ReportExportResult>('report_export', {
      report_id: 'invoice_register',
      filters: {},
      format: 'CSV',
    });
    expect(csv.stub).toBe(false);
    expect(csv.content?.split('\n')[0]).toContain('Number');
    const xlsx = await m.call<unknown, ReportExportResult>('report_export', {
      report_id: 'invoice_register',
      filters: {},
      format: 'XLSX',
    });
    expect(xlsx.stub).toBe(true);
    expect(xlsx.content).toBeNull();
  });

  it('f01_ac_002_settings_commands_are_forbidden_for_a_cashier', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    expect((await rejection(m.call('settings_get_all', {}))).code).toBe('FORBIDDEN');
    expect((await rejection(m.call('users_list', {}))).code).toBe('FORBIDDEN');
  });
});
