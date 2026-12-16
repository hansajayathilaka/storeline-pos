import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type {
  AuditPage,
  BackupRunResult,
  Cheque,
  CompanyProfile,
  InvoiceDraft,
  InvoiceLine,
  MechanicCard,
  PrinterSetup,
  Quotation,
  QuotationConvertResult,
  SalesInvoice,
  SalesReturn,
  SalesReturnDraft,
  SalesReturnValidateResult,
  Session,
} from '../types';
import { buildSeed } from './db';
import { MockTransport } from './MockTransport';
import { encodePrice } from './handlers/labels';

function mock(now = () => 1_000_000): MockTransport {
  return new MockTransport({ latency: 'zero', persist: false, today: '2026-12-12', now });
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

const today = '2026-12-12';
const db0 = buildSeed(today);
const item = (code: string) => {
  const found = db0.items.find((i) => i.code === code);
  if (!found) throw new Error(code);
  return found;
};

function invoiceLine(code: string, qty: number, price: number): InvoiceLine {
  const it = item(code);
  return {
    line_no: 1,
    item_id: it.id,
    item_code: it.code,
    description: it.description,
    qty,
    unit: it.unit,
    unit_price: price,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: price,
    amount: price * (qty / 1000),
  };
}

function invoiceDraft(
  lines: InvoiceLine[],
  tenders: InvoiceDraft['tenders'],
  customer_id: number | null,
  mechanic_id: number | null = null,
): InvoiceDraft {
  return {
    draft_id: `p1-${Math.random().toString(36).slice(2)}`,
    business_date: today,
    customer_id,
    customer_name: customer_id === null ? 'Walk-in' : `Customer ${customer_id}`,
    customer_phone: '',
    salesperson_user_id: 3,
    mechanic_id,
    vehicle_no: '',
    invoice_discount_bp: 0,
    invoice_discount_amount: 0,
    lines,
    tenders,
    notes: '',
  };
}

describe('slice 6 seed (plan §10)', () => {
  it('seeds the P1 demo volumes', () => {
    expect(db0.quotations).toHaveLength(8);
    expect(db0.sales_returns).toHaveLength(4);
    expect(db0.cheques).toHaveLength(6);
    expect(db0.mechanics).toHaveLength(8);
    expect(db0.commission_entries.length).toBeGreaterThan(0);
    expect(db0.audit_log.length).toBeGreaterThanOrEqual(100);
  });
});

describe('slice 6 quotations (F08)', () => {
  it('f08_ac_001_saving_a_quotation_leaves_stock_and_receivables_unchanged', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const it = item('MBRK CT100 01');
    const before = await m.call<unknown, { on_hand: number }>('items_card', { id: it.id });
    const draft = {
      kind: 'QUOTE' as const,
      business_date: today,
      valid_until: '2026-12-26',
      customer_id: 1,
      customer_name: 'Lakmal Auto Garage',
      customer_phone: '',
      mechanic_id: null,
      lines: [invoiceLine('MBRK CT100 01', 2000, it.selling_price)],
      notes: '',
    };
    const saved = await m.call<unknown, Quotation>('quotation_save', { draft });
    expect(saved.number).toMatch(/^QT-\d{6}$/);
    expect(saved.status).toBe('DRAFT');
    const after = await m.call<unknown, { on_hand: number }>('items_card', { id: it.id });
    expect(after.on_hand).toBe(before.on_hand);
  });

  it('f08_ac_002_convert_opens_an_invoice_draft_with_the_same_lines_and_prices', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const quotation = await m.call<unknown, Quotation>('quotation_get', { id: 2 });
    expect(quotation.lines).toHaveLength(3);
    const result = await m.call<unknown, QuotationConvertResult>('quotation_convert_to_invoice', {
      id: quotation.id,
    });
    expect(result.draft.lines).toHaveLength(quotation.lines.length);
    result.draft.lines.forEach((line, i) => {
      expect(line.item_id).toBe(quotation.lines[i]?.item_id);
      expect(line.unit_price).toBe(quotation.lines[i]?.unit_price);
    });
    expect(result.quotation.status).toBe('CONVERTED');
  });
});

describe('slice 6 sales returns (F07)', () => {
  it('f07_ac_003_returning_from_a_credit_invoice_lowers_the_customer_balance', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const customer = db0.customers.find(
      (c) => c.is_active && !c.on_hold && c.credit_limit === 0 && c.overdue === 0,
    );
    if (!customer) throw new Error('customer fixture');
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: invoiceDraft(
        [invoiceLine('MBRK CT100 01', 1000, 100000)],
        [{ kind: 'ON_ACCOUNT', amount: 100000 }],
        customer.id,
      ),
      acknowledged_warnings: [],
      client_request_id: 'p1-credit-invoice',
    });
    const before = await m.call<unknown, { customer: { balance: number } }>('customers_card', {
      id: customer.id,
    });

    const draft = await m.call<unknown, SalesReturnDraft>('sales_return_from_invoice', {
      invoice_id: inv.id,
    });
    draft.lines[0]!.return_qty = 1000;
    draft.refund_method = 'ACCOUNT';
    const checked = await m.call<unknown, SalesReturnValidateResult>('sales_return_validate', {
      draft,
    });
    expect(checked.errors).toHaveLength(0);
    const posted = await m.call<unknown, SalesReturn>('sales_return_post', {
      draft,
      client_request_id: 'p1-return-1',
    });
    expect(posted.status).toBe('POSTED');
    const after = await m.call<unknown, { customer: { balance: number } }>('customers_card', {
      id: customer.id,
    });
    expect(after.customer.balance).toBeLessThan(before.customer.balance);
  });
});

describe('slice 6 cheques (F11)', () => {
  it('f11_ac_001_a_post_dated_cheque_is_not_offered_for_deposit_until_due', async () => {
    const m = mock();
    await login(m, 'ACC', '5555');
    const next7 = await m.call<unknown, Cheque[]>('cheques_search', { due: 'NEXT7' });
    expect(next7.some((c) => c.cheque_no === '558842')).toBe(false);
    const early = await rejection(m.call('cheque_action', { cheque_id: 2, action: 'DEPOSIT' }));
    expect(early.code).toBe('VALIDATION');
  });
});

describe('slice 6 mechanics and commission (F15)', () => {
  it('f15_ac_001_flat_five_percent_creates_a_pending_commission_entry', async () => {
    const m = mock();
    await login(m, 'MGR', '2222');
    const mechanic = db0.mechanics.find((x) => x.code === 'A-02');
    if (!mechanic) throw new Error('mechanic fixture');
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: invoiceDraft(
        [invoiceLine('MBRK CT100 01', 1000, 100000)],
        [{ kind: 'CASH', amount: 100000 }],
        null,
        mechanic.id,
      ),
      acknowledged_warnings: [],
      client_request_id: 'p1-commission-invoice',
    });
    const card = await m.call<unknown, MechanicCard>('mechanics_card', { id: mechanic.id });
    const entry = card.entries.find((e) => e.source_no === inv.number);
    expect(entry).toBeDefined();
    expect(entry?.base_amount).toBe(100000);
    expect(entry?.amount).toBe(Math.round((100000 * mechanic.commission_bp) / 10000));
    expect(entry?.status).toBe('PENDING');
  });
});

describe('slice 6 audit log (F21)', () => {
  it('f21_ac_001_a_company_update_writes_an_audit_row', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const company: CompanyProfile = {
      business_name: 'Buddhika Motors',
      proprietor: 'Demo Proprietor',
      address1: 'No. 1, Example Street',
      address2: 'Sample Town',
      address3: '',
      phone1: '037 555 0145',
      phone2: '071 555 0145',
      email: 'sales@buddhikamotors.example',
      registration_no: 'REG-0001',
      tax_registration_no: '',
      tagline: 'Dealers of Motorcycle & Three-Wheeler Parts',
      document_footer: 'Thank you!',
    };
    await m.call('company_update', company);
    const page = await m.call<unknown, AuditPage>('audit_search', {
      filter: { entity: 'company' },
      limit: 10,
      offset: 0,
    });
    expect(page.rows.length).toBeGreaterThan(0);
    expect(page.rows[0]?.user_code).toBe('OWNER');
    expect(page.rows[0]?.action).toBe('UPDATE');
  });

  it('f21_ac_002_a_cashier_cannot_read_the_audit_log', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    expect((await rejection(m.call('audit_search', { filter: {} }))).code).toBe('FORBIDDEN');
  });
});

describe('slice 6 backup (F20)', () => {
  it('f20_ac_004_backup_now_succeeds_and_warns_about_the_missing_usb_target', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const result = await m.call<unknown, BackupRunResult>('backup_run', {});
    expect(result.info.kind).toBe('MANUAL');
    expect(result.info.verified).toBe(true);
    expect(result.warnings.length).toBeGreaterThan(0);
  });
});

describe('slice 6 labels and printing (F14, F19)', () => {
  it('f14_ac_001_coded_prices_use_the_letter_key', async () => {
    expect(encodePrice('BTUSHARIDK', 605)).toBe('RBA');
    expect(encodePrice('BTUSHARIDK', 450)).toBe('HAB');
    const m = mock();
    await login(m, 'STORE', '4444');
    const grn = db0.grns.find((g) => g.status === 'POSTED');
    if (!grn) throw new Error('grn fixture');
    const preview = await m.call<unknown, { labels: { price_code: string }[] }>(
      'labels_sheet_preview',
      { source: { kind: 'GRN', id: grn.id }, template_id: 1 },
    );
    expect(preview.labels.length).toBeGreaterThan(0);
    expect(preview.labels[0]?.price_code).toMatch(/^[A-Z]+$/);
  });

  it('f19_fr_001_printer_setup_lists_profiles_mapping_and_templates', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const setup = await m.call<unknown, PrinterSetup>('printers_setup', {});
    expect(setup.profiles.length).toBeGreaterThan(0);
    expect(setup.mappings.some((x) => x.doc_type === 'SALES_INVOICE')).toBe(true);
    expect(setup.templates.length).toBeGreaterThan(0);
    expect(setup.sample_invoice_id).not.toBeNull();
  });
});
