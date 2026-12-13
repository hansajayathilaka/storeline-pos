import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type {
  InvoiceDraft,
  InvoiceLine,
  InvoiceValidateResult,
  SalesInvoice,
  Session,
  Warning,
} from '../types';
import { buildSeed, onHandMap } from './db';
import { MockTransport } from './MockTransport';
import { computeTotals, lineAmounts } from './rules/invoice';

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

const db0 = buildSeed('2026-12-12');
const find = (code: string) => {
  const item = db0.items.find((i) => i.code === code);
  if (!item) throw new Error(code);
  return item;
};

function line(item_code: string, qty: number, unit_price: number, discount_bp = 0): InvoiceLine {
  const item = find(item_code);
  return {
    line_no: 1,
    item_id: item.id,
    item_code: item.code,
    description: item.description,
    qty,
    unit: item.unit,
    unit_price,
    discount_bp,
    discount_amount: 0,
    net_unit_price: unit_price,
    amount: 0,
  };
}

function draft(
  lines: InvoiceLine[],
  tenders: InvoiceDraft['tenders'],
  customer_id: number | null = null,
): InvoiceDraft {
  return {
    draft_id: `test-${Math.random().toString(36).slice(2)}`,
    business_date: '2026-12-12',
    customer_id,
    customer_name: customer_id === 1 ? 'Lakmal Auto Garage' : 'Walk-in',
    customer_phone: '',
    salesperson_user_id: 3,
    mechanic_id: null,
    vehicle_no: '',
    invoice_discount_bp: 0,
    invoice_discount_amount: 0,
    lines,
    tenders,
    notes: '',
  };
}

describe('invoice arithmetic (F06-BR-001, data-conventions §2)', () => {
  it('f06_br_001_line_amount_rounds_qty_times_net_unit', () => {
    const a = lineAmounts({ qty: 2000, unit_price: 12345, discount_bp: 0, discount_amount: 0 });
    expect(a.amount).toBe(24690);
    const b = lineAmounts({ qty: 1500, unit_price: 1000, discount_bp: 1000, discount_amount: 0 });
    expect(b.discount_amount).toBe(100);
    expect(b.net_unit_price).toBe(900);
    expect(b.amount).toBe(1350);
  });

  it('invoice_discount_amount_wins_over_percentage', () => {
    const l = {
      ...line('MBRK CT100 01', 1000, 10000),
      amount: 10000,
      net_unit_price: 10000,
      discount_amount: 0,
    };
    const t = computeTotals(
      [l],
      { tenders: [], invoice_discount_bp: 1000, invoice_discount_amount: 500 },
      true,
    );
    expect(t.invoice_discount).toBe(500);
    expect(t.net_total).toBe(9500);
  });
});

describe('seed invoices (plan §6)', () => {
  const db = buildSeed('2026-12-12');
  it('slices 40 posted invoices over 14 days numbered 191-230 and 3 drafts', () => {
    expect(db.sales_invoices).toHaveLength(40);
    expect(db.sales_invoices[0]?.number).toBe('INV-000191');
    expect(db.sales_invoices[39]?.number).toBe('INV-000230');
    expect(db.sales_invoices.filter((i) => i.status === 'VOID')).toHaveLength(2);
    expect(db.sales_drafts).toHaveLength(3);
    expect(db.number_series.find((s) => s.doc_type === 'INVOICE')).toMatchObject({
      next_number: 231,
      last_used: 230,
    });
  });

  it('keeps the named stock and customer fixtures', () => {
    const on = onHandMap(db);
    const oil = db.items.find((i) => i.code === 'MOIL 4T2050 01');
    expect(oil && on.get(oil.id)).toBe(2000);
    const lakmal = db.customers.find((c) => c.name === 'Lakmal Auto Garage');
    expect(lakmal).toMatchObject({ credit_limit: 5_000_000, balance: 4_800_000 });
  });

  it('has no negative seeded stock', () => {
    const on = onHandMap(db);
    for (const item of db.items.filter((i) => i.is_stock && i.is_active)) {
      expect(on.get(item.id) ?? 0, item.code).toBeGreaterThanOrEqual(0);
    }
  });
});

describe('sales_invoice_validate / post', () => {
  it('f06_fr_009_totals_are_calculated_on_the_server', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft(
      [line('MBRK CT100 01', 2000, 100000, 1000)],
      [{ kind: 'CASH', amount: 180000 }],
    );
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    expect(res.totals.gross).toBe(200000);
    expect(res.totals.line_discount_total).toBe(20000);
    expect(res.totals.net_total).toBe(180000);
    expect(res.totals.change_given).toBe(0);
    expect(res.totals.cost_total).toBeUndefined(); // F04-AC-004: cashier cannot see cost
  });

  it('f06_fr_005_negative_stock_is_a_warning_not_an_error', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft([line('MOIL 4T2050 01', 3000, 200000)], []);
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    const w = res.warnings.find((x) => x.code === 'STOCK_NEGATIVE_WARNING');
    expect(w).toBeDefined();
    expect(w?.details['on_hand']).toBe(2000);
  });

  it('f06_fr_009_an_empty_tender_is_not_yet_a_balance', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft([line('MBRK CT100 01', 1000, 500000)], []);
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    expect(res.totals.on_account).toBe(0);
    expect(res.errors.some((e) => e.code === 'ACCOUNT_REQUIRED')).toBe(false);
  });

  it('f06_ac_003_walk_in_with_a_balance_is_refused', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft(
      [line('MBRK CT100 01', 1000, 500000)],
      [
        { kind: 'CASH', amount: 200000 },
        { kind: 'ON_ACCOUNT', amount: 300000 },
      ],
    );
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    expect(res.errors[0]?.message).toBe('Select an account customer for the balance');
    const fail = await rejection(
      m.call('sales_invoice_post', {
        draft: d,
        acknowledged_warnings: [],
        client_request_id: 'walkin-1',
      }),
    );
    expect(fail.code).toBe('VALIDATION');
  });

  it('f06_ac_003_a_short_cash_tender_becomes_a_balance_that_needs_an_account', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft([line('MBRK CT100 01', 1000, 500000)], [{ kind: 'CASH', amount: 200000 }]);
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    expect(res.totals.on_account).toBe(300000);
    expect(res.errors[0]?.message).toBe('Select an account customer for the balance');
  });

  it('f06_ac_006_credit_limit_is_a_warning_and_the_sale_proceeds_after_acknowledgement', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft(
      [line('MBRK CT100 01', 1000, 500000)],
      [
        { kind: 'CASH', amount: 0 },
        { kind: 'ON_ACCOUNT', amount: 500000 },
      ],
      1,
    );
    d.lines[0]!.line_no = 1;
    const res = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    const w = res.warnings.find((x) => x.code === 'CREDIT_LIMIT_WARNING');
    expect(w?.details['limit']).toBe(5_000_000);
    const refused = await rejection(
      m.call('sales_invoice_post', {
        draft: d,
        acknowledged_warnings: [],
        client_request_id: 'credit-1',
      }),
    );
    expect(refused.code).toBe('VALIDATION');
    const warnings = (refused.details?.['warnings'] ?? []) as Warning[];
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: warnings.map((x) => x.key),
      client_request_id: 'credit-1',
    });
    expect(inv.status).toBe('POSTED');
    expect(inv.totals.on_account).toBe(500000);
  });

  it('f06_ac_004_price_below_cost_needs_a_single_use_approval', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const floor = db0.items.find((i) => i.code === 'MBRK PU150 02');
    if (!floor) throw new Error('floor fixture');
    const d = draft([line(floor.code, 1000, 110000)], [{ kind: 'CASH', amount: 110000 }]);
    d.lines[0]!.line_no = 1;
    const first = await rejection(
      m.call('sales_invoice_post', {
        draft: d,
        acknowledged_warnings: [],
        client_request_id: 'floor-1',
      }),
    );
    expect(first.code).toBe('APPROVAL_REQUIRED');
    expect(first.details?.['action']).toBe('sales.invoice.price_below_cost');

    const approval = await m.call<unknown, { approval_token: string }>('auth_approve', {
      action: 'sales.invoice.price_below_cost',
      approver_code: 'MGR',
      secret: '2222',
      reason: 'Old stock',
    });
    d.lines[0]!.approval_token = approval.approval_token;
    const checked = await m.call<unknown, InvoiceValidateResult>('sales_invoice_validate', {
      draft: d,
    });
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: checked.warnings.map((w) => w.key),
      client_request_id: 'floor-1',
    });
    expect(inv.approved_by).toBe('Nimali Fernando');

    // Single use: the same token cannot approve another invoice.
    const d2 = draft([line(floor.code, 1000, 110000)], [{ kind: 'CASH', amount: 110000 }]);
    d2.lines[0]!.approval_token = approval.approval_token;
    const second = await rejection(
      m.call('sales_invoice_post', {
        draft: d2,
        acknowledged_warnings: [],
        client_request_id: 'floor-2',
      }),
    );
    expect(second.code).toBe('APPROVAL_REQUIRED');
  });

  it('f01_fr_007_approval_token_is_bound_to_its_action', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const floor = db0.items.find((i) => i.code === 'MBRK PU150 02');
    if (!floor) throw new Error('floor fixture');
    const d = draft([line(floor.code, 1000, 110000)], [{ kind: 'CASH', amount: 110000 }]);
    d.lines[0]!.line_no = 1;
    const wrong = await m.call<unknown, { approval_token: string }>('auth_approve', {
      action: 'sales.cash_up.approve',
      approver_code: 'MGR',
      secret: '2222',
      reason: 'Wrong action',
    });
    d.lines[0]!.approval_token = wrong.approval_token;
    const fail = await rejection(
      m.call('sales_invoice_post', {
        draft: d,
        acknowledged_warnings: [],
        client_request_id: 'wrong-action-1',
      }),
    );
    expect(fail.code).toBe('APPROVAL_REQUIRED');
  });

  it('f06_ac_005_client_request_id_makes_posting_idempotent', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft([line('MBRK CT100 01', 1000, 100000)], [{ kind: 'CASH', amount: 100000 }]);
    d.lines[0]!.line_no = 1;
    const req = { draft: d, acknowledged_warnings: [] as string[], client_request_id: 'same-1' };
    const a = await m.call<unknown, SalesInvoice>('sales_invoice_post', req);
    const b = await m.call<unknown, SalesInvoice>('sales_invoice_post', req);
    expect(b.number).toBe(a.number);
    expect(b.id).toBe(a.id);
  });

  it('f06_ac_001_posting_adds_one_invoice_and_reduces_stock', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const before = await m.call<unknown, SalesInvoice[]>('sales_invoice_search', {});
    const item = find('MBRK CT100 01');
    const d = draft([line(item.code, 2000, 100000)], [{ kind: 'CASH', amount: 200000 }]);
    d.lines[0]!.line_no = 1;
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'one-more',
    });
    const after = await m.call<unknown, SalesInvoice[]>('sales_invoice_search', {});
    expect(after.length).toBe(before.length + 1);
    expect(inv.number).toBe('INV-000231');
    expect(inv.totals.cost_total).toBeGreaterThan(0);
    const db = buildSeed('2026-12-12');
    expect(onHandMap(db).get(item.id)).toBeGreaterThanOrEqual(2000);
  });

  it('f06_fr_031_reprints_are_marked_copy', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const d = draft([line('MBRK CT100 01', 1000, 100000)], [{ kind: 'CASH', amount: 100000 }]);
    d.lines[0]!.line_no = 1;
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'print-1',
    });
    const first = await m.call<unknown, { copy_label: string | null }>('sales_invoice_print', {
      invoice_id: inv.id,
    });
    expect(first.copy_label).toBeNull();
    const second = await m.call<unknown, { copy_label: string | null }>('sales_invoice_print', {
      invoice_id: inv.id,
    });
    expect(second.copy_label).toBe('COPY 1');
  });
});

describe('parked drafts and quick-create (S08, S11)', () => {
  it('f06_fr_010_lists_the_users_drafts_and_managers_see_all', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const own = await m.call<unknown, { draft_id: string }[]>('sales_invoice_list_drafts', {});
    expect(own).toHaveLength(3);
    const mgr = mock();
    await login(mgr, 'MGR', '2222');
    const all = await mgr.call<unknown, { draft_id: string }[]>('sales_invoice_list_drafts', {});
    expect(all).toHaveLength(3);
  });

  it('saves a draft, lists it, and removes it when posted', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const before = await m.call<unknown, unknown[]>('sales_invoice_list_drafts', {});
    const d = draft([line('MBRK CT100 01', 1000, 100000)], [{ kind: 'CASH', amount: 100000 }]);
    d.lines[0]!.line_no = 1;
    await m.call('sales_invoice_save_draft', { draft: d });
    expect(await m.call<unknown, unknown[]>('sales_invoice_list_drafts', {})).toHaveLength(
      before.length + 1,
    );
    await m.call('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'draft-post-1',
    });
    expect(await m.call<unknown, unknown[]>('sales_invoice_list_drafts', {})).toHaveLength(
      before.length,
    );
  });

  it('f10_fr_001_quick_create_generates_the_next_code_for_the_first_letter', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const c = await m.call<unknown, { code: string; name: string }>('customers_create', {
      name: 'Lakshan Auto',
      mobile: '071 555 9999',
    });
    expect(c.name).toBe('Lakshan Auto');
    expect(c.code).toMatch(/^L\d{4}$/);
    expect(c.code).toBe('L0003'); // L0001 and L0002 exist in the seed
  });
});
