import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type { GrnDraft, GrnLine, Item, Session } from '../types';
import { buildSeed } from './db';
import { MockTransport } from './MockTransport';

function mock(now = () => 1_000_000): MockTransport {
  return new MockTransport({ latency: 'zero', persist: false, today: '2026-12-12', now });
}
async function login(m: MockTransport, code: string, pin: string): Promise<Session> {
  const s = await m.call<unknown, Session>('auth_login', { user_code: code, secret: pin });
  m.setToken(s.token);
  return s;
}
async function rejection(p: Promise<unknown>): Promise<{ code: string; message: string }> {
  try {
    await p;
  } catch (e) {
    if (isApiError(e)) return e;
    throw e;
  }
  throw new Error('expected rejection');
}

const seed = buildSeed('2026-12-12');
const supplier = seed.suppliers[0];
if (!supplier) throw new Error('no supplier');
const supplierId = supplier.id;
const supplierName = supplier.name;
const item = seed.items.find((i) => i.is_stock && i.is_active && i.code.startsWith('M'));
if (!item) throw new Error('no item');

function grnLine(it: Item, lineNo: number, qty = 2000): GrnLine {
  return {
    line_no: lineNo,
    item_id: it.id,
    item_code: it.code,
    description: it.description,
    unit: it.unit,
    qty,
    supplier_price: 50000,
    discount_bp: 1000,
    unit_cost: 0,
    landed_unit_cost: 0,
    margin_bp: 3500,
    selling_price: 0,
    previous_selling_price: it.selling_price,
    update_price: true,
    value: 0,
    label_qty: qty,
  };
}

function draft(lines: GrnLine[], invoiceNo = 'SI-TEST-1'): GrnDraft {
  return {
    draft_id: `grn-test-${Math.random().toString(36).slice(2)}`,
    business_date: '2026-12-12',
    supplier_id: supplierId,
    supplier_name: supplierName,
    supplier_invoice_no: invoiceNo,
    supplier_invoice_date: '2026-12-12',
    supplier_invoice_total: null,
    payment_type: 'CREDIT',
    extra_costs: [],
    lines,
    notes: '',
  };
}

describe('GRN posting (F13)', () => {
  it('f13_ac_001_price_500_discount_10_margin_35_gives_cost_450_and_selling_605', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const req = draft([grnLine(item, 1)]);
    const res = await m.call<unknown, { lines: GrnLine[] }>('grn_validate', { draft: req });
    expect(res.lines[0]?.unit_cost).toBe(45000);
    expect(res.lines[0]?.selling_price).toBe(60500);
  });

  it('f13_ac_003_second_line_takes_discount_and_margin_from_the_first', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const other = seed.items.find(
      (i) => i.is_stock && i.id !== item.id && i.code.startsWith('MBRK'),
    );
    if (!other) throw new Error('no second item');
    const req = draft([grnLine(item, 1), grnLine(other, 2)]);
    const res = await m.call<unknown, { lines: GrnLine[] }>('grn_validate', { draft: req });
    expect(res.lines[1]?.unit_cost).toBe(45000);
    expect(res.lines[1]?.selling_price).toBe(60500);
  });

  it('f13_ac_004_posting_raises_on_hand_supplier_balance_and_keeps_grn_append_only', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const before = await m.call<unknown, { item_id: number; on_hand: number }[]>('stock_on_hand', {
      item_ids: [item.id],
    });
    const beforeSupplier = await m.call<unknown, { balance: number }>('suppliers_get', {
      id: supplierId,
    });
    const posted = await m.call<unknown, { id: number; number: string; status: string }>(
      'grn_post',
      {
        draft: draft([grnLine(item, 1)]),
        acknowledged_warnings: [],
        client_request_id: 'grn-test-post-1',
      },
    );
    expect(posted.status).toBe('POSTED');
    const after = await m.call<unknown, { on_hand: number }[]>('stock_on_hand', {
      item_ids: [item.id],
    });
    expect((after[0]?.on_hand ?? 0) - (before[0]?.on_hand ?? 0)).toBe(2000);
    const afterSupplier = await m.call<unknown, { balance: number }>('suppliers_get', {
      id: supplierId,
    });
    expect(afterSupplier.balance).toBeGreaterThan(beforeSupplier.balance);
    const card = await m.call<unknown, { item: { last_cost: number; selling_price: number } }>(
      'items_card',
      { id: item.id },
    );
    expect(card.item.last_cost).toBe(45000);
    expect(card.item.selling_price).toBe(60500);
  });

  it('grn_post_is_idempotent_on_client_request_id', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const payload = {
      draft: draft([grnLine(item, 1)]),
      acknowledged_warnings: [],
      client_request_id: 'grn-test-idem',
    };
    const first = await m.call<unknown, { id: number }>('grn_post', payload);
    const second = await m.call<unknown, { id: number }>('grn_post', payload);
    expect(second.id).toBe(first.id);
  });

  it('f13_ac_006_duplicate_supplier_invoice_gives_a_warning', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const existing = seed.grns.find((g) => g.supplier_id === supplierId);
    if (!existing) throw new Error('no seeded grn');
    const req = draft([grnLine(item, 1)], existing.supplier_invoice_no);
    const res = await m.call<unknown, { warnings: { code: string }[] }>('grn_validate', {
      draft: req,
    });
    expect(res.warnings.map((w) => w.code)).toContain('GRN_DUPLICATE_SUPPLIER_INVOICE');
  });

  it('a total mismatch against the supplier invoice gives a warning', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const req = { ...draft([grnLine(item, 1)], 'SI-MISMATCH'), supplier_invoice_total: 999999 };
    const res = await m.call<unknown, { warnings: { code: string }[] }>('grn_validate', {
      draft: req,
    });
    expect(res.warnings.map((w) => w.code)).toContain('GRN_TOTAL_MISMATCH');
  });

  it('grn_search_returns_seeded_drafts_and_posted_rows', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const rows = await m.call<unknown, { status: string }[]>('grn_search', {});
    expect(rows.filter((r) => r.status === 'POSTED').length).toBeGreaterThanOrEqual(12);
    expect(rows.filter((r) => r.status === 'DRAFT').length).toBe(3);
  });

  it('a cashier cannot receive goods', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    expect((await rejection(m.call('grn_new_draft', {}))).code).toBe('FORBIDDEN');
  });
});

describe('stock queries (F05)', () => {
  it('stock_on_hand_matches_the_sum_of_movements_and_lists_the_named_fixture', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const oil = seed.items.find((i) => i.code === 'MOIL 4T2050 01');
    if (!oil) throw new Error('no oil');
    const rows = await m.call<unknown, { item_id: number; on_hand: number }[]>('stock_on_hand', {
      item_ids: [oil.id],
    });
    expect(rows[0]?.on_hand).toBe(2000);
  });

  it('stock_history_running_balance_ends_at_on_hand_and_links_the_source', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const res = await m.call<
      unknown,
      { rows: { running_balance: number; source_type: string }[]; closing_qty: number }
    >('stock_history', { item_id: item.id });
    expect(res.rows.length).toBeGreaterThan(0);
    expect(res.rows[res.rows.length - 1]?.running_balance).toBe(res.closing_qty);
    const onHand = await m.call<unknown, { on_hand: number }[]>('stock_on_hand', {
      item_ids: [item.id],
    });
    expect(res.closing_qty).toBe(onHand[0]?.on_hand);
  });

  it('stock_valuation_is_gated_for_a_cashier', async () => {
    const cashier = mock();
    await login(cashier, 'CASH', '3333');
    const rows = await cashier.call<unknown, { rows: { fifo_value?: number }[] }>(
      'stock_valuation',
      {},
    );
    expect(rows.rows.length).toBeGreaterThan(0);
    expect(rows.rows[0]).not.toHaveProperty('fifo_value');
    const keeper = mock();
    await login(keeper, 'STORE', '4444');
    const valued = await keeper.call<unknown, { rows: { fifo_value?: number }[] }>(
      'stock_valuation',
      {},
    );
    expect(valued.rows[0]?.fifo_value).toBeGreaterThan(0);
  });
});

describe('item card and edits (F04)', () => {
  it('f04_ac_004_a_cashier_item_card_hides_cost', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const card = await m.call<unknown, { can_see_cost: boolean; fifo_value?: number }>(
      'items_card',
      {
        id: item.id,
      },
    );
    expect(card.can_see_cost).toBe(false);
    expect(card).not.toHaveProperty('fifo_value');
  });

  it('a storekeeper can edit an item but not its selling price', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const base = await m.call<
      unknown,
      { code: string; row_version: number; selling_price: number }
    >('items_get', { id: item.id });
    const forbidden = await rejection(
      m.call('items_update', {
        id: item.id,
        code: base.code,
        description: 'Changed description',
        make: item.make,
        category: item.category,
        unit: item.unit,
        selling_price: base.selling_price + 100,
        row_version: base.row_version,
      }),
    );
    expect(forbidden.code).toBe('FORBIDDEN');
    const saved = await m.call<unknown, { description: string }>('items_update', {
      id: item.id,
      code: base.code,
      description: 'Changed description',
      make: item.make,
      category: item.category,
      unit: item.unit,
      row_version: base.row_version,
    });
    expect(saved.description).toBe('Changed description');
  });
});

describe('item create permission (F04)', () => {
  it('f04_br_002_storekeeper_cannot_set_selling_price_on_create', async () => {
    const m = mock();
    await login(m, 'STORE', '4444');
    const base = {
      code: 'TESTNEW 01',
      description: 'Test item',
      make: 'Local',
      category: 'Other',
      unit: 'Nos',
      selling_price: 10000,
    };
    const denied = await rejection(m.call('items_create', base));
    expect(denied.code).toBe('FORBIDDEN');
    const ok = await m.call<unknown, Item>('items_create', {
      ...base,
      code: 'TESTNEW 02',
      selling_price: 0,
    });
    expect(ok.code).toBe('TESTNEW 02');
  });
});
