import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type {
  CashUp,
  CashUpDraft,
  DaySummary,
  InvoiceDraft,
  InvoiceLine,
  ReceiptValidateResult,
  SalesInvoice,
  Session,
} from '../types';
import { buildSeed } from './db';
import { MockTransport } from './MockTransport';
import { ledgerFor } from './rules/ar';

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

const dbi = buildSeed('2026-12-12');
const found = dbi.items.find((i) => i.code === 'MBRK CT100 01');
if (!found) throw new Error('fixture item');
const item = found;

function line(qty: number, unitPrice: number): InvoiceLine {
  return {
    line_no: 1,
    item_id: item.id,
    item_code: item.code,
    description: item.description,
    qty,
    unit: item.unit,
    unit_price: unitPrice,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: unitPrice,
    amount: 0,
  };
}

function draft(
  lines: InvoiceLine[],
  tenders: InvoiceDraft['tenders'],
  customerId: number | null,
  customerName = 'Walk-in',
): InvoiceDraft {
  return {
    draft_id: `ar-test-${Math.random().toString(36).slice(2)}`,
    business_date: '2026-12-12',
    customer_id: customerId,
    customer_name: customerName,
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

describe('receivables ledger (F10-BR-001, F10-FR-012)', () => {
  it('f10_br_001_customer_balance_equals_open_items_and_ledger_closing', () => {
    const db = buildSeed('2026-12-12');
    for (const customer of db.customers) {
      const open = db.ar_open_items
        .filter((i) => i.customer_id === customer.id)
        .reduce((a, i) => a + i.open_amount, 0);
      expect(open, customer.code).toBe(customer.balance);
      const ledger = ledgerFor(db, customer.id);
      const closing = ledger.length > 0 ? ledger[ledger.length - 1]?.running_balance : 0;
      expect(closing, customer.code).toBe(customer.balance);
    }
  });

  it('f10_ac_004_ageing_total_equals_total_receivables', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const ageing = await m.call<unknown, { grand_total: number }>('ar_ageing', {});
    const customers = await m.call<unknown, { balance: number }[]>('customers_search', {
      query: '',
    });
    const total = customers.reduce((a, c) => a + c.balance, 0);
    expect(ageing.grand_total).toBe(total);
  });
});

describe('receipts (F10-FR-020…022)', () => {
  it('f10_ac_001_receipt_allocates_oldest_due_first', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const before = await m.call<unknown, { id: number; balance: number }[]>('customers_search', {
      query: 'Dinesh',
    });
    const customer = before[0];
    if (!customer) throw new Error('customer fixture');
    const preview = await m.call<unknown, ReceiptValidateResult>('receipt_validate', {
      customer_id: customer.id,
      amount: 5_000_000,
    });
    expect(preview.allocations).toHaveLength(2);
    expect(preview.allocations[0]?.proposed).toBe(4_250_000); // overdue part first
    expect(preview.advance_amount).toBe(0);

    const result = await m.call<
      unknown,
      { receipt: { number: string }; customer: { balance: number } }
    >('receipt_post', {
      customer_id: customer.id,
      tenders: [{ kind: 'CASH', amount: 5_000_000 }],
      client_request_id: 'rc-1',
    });
    expect(result.receipt.number).toBe('RC-000119');
    expect(result.customer.balance).toBe(customer.balance - 5_000_000);
  });

  it('f10_ac_002_a_receipt_above_the_open_total_becomes_an_advance', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const ajith = await m.call<unknown, { id: number; balance: number }[]>('customers_search', {
      query: 'Ajith',
    });
    const customer = ajith[0];
    if (!customer) throw new Error('customer fixture');
    const result = await m.call<
      unknown,
      { receipt: { advance_amount: number }; customer: { balance: number } }
    >('receipt_post', {
      customer_id: customer.id,
      tenders: [{ kind: 'CASH', amount: 1_000_000 }],
      client_request_id: 'rc-advance',
    });
    expect(result.receipt.advance_amount).toBe(1_000_000);
    expect(result.customer.balance).toBe(-1_000_000);
  });

  it('f10_ac_002_receipt_posting_is_idempotent', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const req = {
      customer_id: 1,
      tenders: [{ kind: 'CASH' as const, amount: 100_000 }],
      client_request_id: 'rc-same',
    };
    const a = await m.call<unknown, { receipt: { id: number } }>('receipt_post', req);
    const b = await m.call<unknown, { receipt: { id: number } }>('receipt_post', req);
    expect(b.receipt.id).toBe(a.receipt.id);
  });
});

describe('credit invoices and void (F06-FR-033, F06-AC-007)', () => {
  it('f06_fr_033_void_reverses_stock_and_marks_the_invoice_void', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const d = draft(
      [line(1000, item.selling_price)],
      [{ kind: 'CASH', amount: item.selling_price }],
      null,
    );
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'void-source',
    });
    const voided = await m.call<unknown, SalesInvoice>('sales_invoice_void', {
      invoice_id: inv.id,
      reason: 'Keyed in error',
      client_request_id: 'void-1',
    });
    expect(voided.status).toBe('VOID');
    expect(voided.void_reason).toBe('Keyed in error');
    expect(voided.number).toBe(inv.number);
    const idempotent = await m.call<unknown, SalesInvoice>('sales_invoice_void', {
      invoice_id: inv.id,
      reason: 'Again',
      client_request_id: 'void-1',
    });
    expect(idempotent.status).toBe('VOID');
  });

  it('f06_fr_033_void_of_a_credit_invoice_clears_the_receivable', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const ajith = await m.call<unknown, { id: number; name: string }[]>('customers_search', {
      query: 'Ajith',
    });
    const customer = ajith[0];
    if (!customer) throw new Error('customer fixture');
    const d = draft(
      [line(1000, item.selling_price)],
      [{ kind: 'ON_ACCOUNT', amount: item.selling_price }],
      customer.id,
      customer.name,
    );
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'void-credit-clean',
    });
    await m.call('sales_invoice_void', {
      invoice_id: inv.id,
      reason: 'Customer cancelled',
      client_request_id: 'void-credit-clean-2',
    });
    const card = await m.call<
      unknown,
      { customer: { balance: number }; ledger: { running_balance: number }[] }
    >('customers_card', { id: customer.id });
    expect(card.customer.balance).toBe(0);
    const closing = card.ledger[card.ledger.length - 1]?.running_balance;
    expect(closing).toBe(0);
  });

  it('f06_ac_007_void_is_refused_after_a_receipt_was_allocated', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const ajith = await m.call<unknown, { id: number; name: string }[]>('customers_search', {
      query: 'Ajith',
    });
    const customer = ajith[0];
    if (!customer) throw new Error('customer fixture');
    const d = draft(
      [line(1000, item.selling_price)],
      [{ kind: 'ON_ACCOUNT', amount: item.selling_price }],
      customer.id,
      customer.name,
    );
    const inv = await m.call<unknown, SalesInvoice>('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'void-credit',
    });
    expect(inv.totals.on_account).toBe(item.selling_price);
    const card = await m.call<unknown, { customer: { balance: number } }>('customers_card', {
      id: customer.id,
    });
    expect(card.customer.balance).toBe(item.selling_price);

    await m.call('receipt_post', {
      customer_id: customer.id,
      tenders: [{ kind: 'CASH', amount: 1_000 }],
      client_request_id: 'rc-against',
    });
    const refused = await rejection(
      m.call('sales_invoice_void', {
        invoice_id: inv.id,
        reason: 'Try',
        client_request_id: 'void-credit-2',
      }),
    );
    expect(refused.code).toBe('VALIDATION');
    expect(refused.message).toMatch(/receipt is allocated/i);
  });

  it('f06_fr_033_void_refused_for_an_older_invoice', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const old = dbi.sales_invoices.find(
      (i) => i.business_date < '2026-12-12' && i.status === 'POSTED',
    );
    if (!old) throw new Error('old invoice fixture');
    const refused = await rejection(
      m.call('sales_invoice_void', {
        invoice_id: old.id,
        reason: 'Too late',
        client_request_id: 'void-old',
      }),
    );
    expect(refused.code).toBe('VALIDATION');
  });
});

describe('day end (F06-FR-040, F06-FR-041)', () => {
  it('f06_fr_040_day_summary_adds_a_cash_sale_to_expected_cash', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const before = await m.call<unknown, DaySummary>('sales_day_summary', {});
    const d = draft([line(1000, 100_000)], [{ kind: 'CASH', amount: 100_000 }], null);
    await m.call('sales_invoice_post', {
      draft: d,
      acknowledged_warnings: [],
      client_request_id: 'day-sale',
    });
    const after = await m.call<unknown, DaySummary>('sales_day_summary', {});
    expect(after.cash_sales - before.cash_sales).toBe(100_000);
    expect(after.expected_cash - before.expected_cash).toBe(100_000);
    expect(after.invoice_count).toBe(before.invoice_count + 1);
  });

  it('f06_fr_041_cash_up_requires_approval_for_a_difference', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const cashDraft = await m.call<unknown, CashUpDraft>('cash_up_create', {});
    cashDraft.denominations = [{ value: 1, count: cashDraft.expected_cash + 500 }];
    const refused = await rejection(
      m.call('cash_up_post', { draft: cashDraft, client_request_id: 'cu-1' }),
    );
    expect(refused.code).toBe('APPROVAL_REQUIRED');
    const approval = await m.call<unknown, { approval_token: string }>('auth_approve', {
      action: 'sales.cash_up.approve',
      approver_code: 'MGR',
      secret: '2222',
      reason: 'Till count',
    });
    const cashUp = await m.call<unknown, CashUp>('cash_up_post', {
      draft: cashDraft,
      approval_token: approval.approval_token,
      client_request_id: 'cu-1',
    });
    expect(cashUp.difference).toBe(500);
    expect(cashUp.approved_by).toBe('Nimali Fernando');
  });
});

describe('dashboard binding (F18-FR-007)', () => {
  it('returns recent invoices filtered by role', async () => {
    const owner = mock();
    await login(owner, 'OWNER', '1111');
    const od = await owner.call<unknown, { recent_invoices: SalesInvoice[] }>('dashboard_get', {});
    expect(od.recent_invoices.length).toBeGreaterThan(0);
    expect(od.recent_invoices.length).toBeLessThanOrEqual(5);

    const cashier = mock();
    await login(cashier, 'CASH', '3333');
    const cd = await cashier.call<unknown, { recent_invoices: SalesInvoice[] }>(
      'dashboard_get',
      {},
    );
    expect(cd.recent_invoices.every((i) => i.posted_by === 'CASH')).toBe(true);
  });
});
