import { describe, expect, it } from 'vitest';
import { isApiError } from '../transport';
import type { Session } from '../types';
import { buildSeed, onHandMap } from './db';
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

describe('seed (plan §6)', () => {
  const db = buildSeed('2026-12-12');
  it('has the agreed volumes', () => {
    expect(db.items).toHaveLength(120);
    expect(db.customers).toHaveLength(25);
    expect(db.suppliers).toHaveLength(15);
    expect(db.users.map((u) => u.role_code).sort()).toEqual([
      'ACCOUNTANT',
      'CASHIER',
      'MANAGER',
      'OWNER',
      'STOREKEEPER',
    ]);
  });
  it('is deterministic', () => {
    expect(JSON.stringify(buildSeed('2026-12-12'))).toBe(JSON.stringify(db));
  });
  it('keeps item codes unique and money as integers', () => {
    expect(new Set(db.items.map((i) => i.code)).size).toBe(120);
    for (const i of db.items) {
      expect(Number.isInteger(i.selling_price) && Number.isInteger(i.last_cost)).toBe(true);
      expect(i.code).toMatch(/^[MTG][A-Z]{3} \S+ \d{2}$/);
    }
    const prices = db.items.filter((i) => i.is_stock).map((i) => i.selling_price);
    expect(Math.min(...prices)).toBeGreaterThanOrEqual(18000);
    expect(Math.max(...prices)).toBeLessThanOrEqual(3850000);
  });
  it('contains the named fixtures', () => {
    const on = onHandMap(db);
    const oil = db.items.find((i) => i.code === 'MOIL 4T2050 01');
    expect(oil && on.get(oil.id)).toBe(2000);
    const lakmal = db.customers.find((c) => c.name === 'Lakmal Auto Garage');
    expect(lakmal).toMatchObject({ credit_limit: 5_000_000, balance: 4_800_000 });
    expect(db.customers.some((c) => c.on_hold)).toBe(true);
    expect(db.customers.some((c) => c.overdue > 0)).toBe(true);
    const floor = db.items.find((i) => i.last_cost === 120000 && i.selling_price === 145000);
    expect(floor).toBeDefined();
    expect(db.items.filter((i) => !i.is_active)).toHaveLength(2);
    expect(db.items.filter((i) => i.barcodes.length > 0)).toHaveLength(8);
    expect(db.items.filter((i) => i.unit_allows_decimals).length).toBeGreaterThanOrEqual(1);
    expect(db.items.filter((i) => !i.is_stock)).toHaveLength(4);
  });
  it('has valid EAN-13 barcodes', () => {
    for (const code of db.items.flatMap((i) => i.barcodes)) {
      const d = [...code].map(Number);
      const sum = d.slice(0, 12).reduce((a, n, i) => a + n * (i % 2 === 0 ? 1 : 3), 0);
      expect(code).toHaveLength(13);
      expect((10 - (sum % 10)) % 10).toBe(d[12]);
    }
  });
  it('customer codes follow F10-FR-001', () => {
    for (const c of buildSeed().customers) expect(c.code).toBe(`${c.name[0]}${c.code.slice(1)}`);
    expect(buildSeed().customers.map((c) => c.code)).toContain('A0001');
  });
});

describe('MockTransport', () => {
  it('f01_fr_002_logs_in_with_code_and_pin_and_returns_permissions', async () => {
    const m = mock();
    const s = await login(m, 'cash', '3333');
    expect(s.user.roles).toEqual(['CASHIER']);
    expect(s.permissions).toContain('sales.invoice.create');
    expect(s.permissions).not.toContain('items.view_cost');
    expect(s.settings['labels.price_code_key']).toBeUndefined(); // owner-only, never sent (PA-10)
    expect(s.business_date).toBe('2026-12-12');
  });

  it('f01_ac_003_five_wrong_pins_lock_the_user_for_five_minutes', async () => {
    let t = 1_000_000;
    const m = mock(() => t);
    for (let i = 0; i < 5; i++)
      expect((await rejection(m.call('auth_login', { user_code: 'CASH', secret: 'x' }))).code).toBe(
        'AUTH_INVALID',
      );
    expect(
      (await rejection(m.call('auth_login', { user_code: 'CASH', secret: '3333' }))).code,
    ).toBe('AUTH_LOCKED');
    t += 5 * 60_000 + 1;
    await expect(login(m, 'CASH', '3333')).resolves.toBeDefined();
  });

  it('f01_ac_002_cashier_settings_commands_return_forbidden', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    for (const cmd of [
      'settings_get_all',
      'number_series_list',
      'users_list',
      'roles_list',
    ] as const) {
      expect((await rejection(m.call(cmd, {}))).code, cmd).toBe('FORBIDDEN');
    }
    const o = mock();
    await login(o, 'OWNER', '1111');
    await expect(o.call('settings_get_all', {})).resolves.toBeInstanceOf(Array);
  });

  it('rejects calls without a session', async () => {
    expect((await rejection(mock().call('items_search', { query: '' }))).code).toBe('AUTH_INVALID');
  });

  it('f04_ac_004_cost_is_hidden_without_items_view_cost', async () => {
    const cashier = mock();
    await login(cashier, 'CASH', '3333');
    const hits = await cashier.call<unknown, { id: number; last_cost?: number }[]>('items_search', {
      query: 'plug ct100',
    });
    expect(hits.length).toBeGreaterThan(0);
    expect(hits[0]).not.toHaveProperty('last_cost');
    const item = await cashier.call<unknown, { last_cost: number; margin_bp: number }>(
      'items_get',
      { id: hits[0]?.id },
    );
    expect(item.last_cost).toBe(0);
    expect(item.margin_bp).toBe(0);

    const keeper = mock();
    await login(keeper, 'STORE', '4444');
    const kh = await keeper.call<unknown, { last_cost?: number }[]>('items_search', {
      query: 'plug ct100',
    });
    expect(kh[0]?.last_cost).toBeGreaterThan(0);
  });

  it('pa_08_exact_code_search_returns_that_item_first', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const hits = await m.call<unknown, { code: string }[]>('items_search', {
      query: 'moil 4t2050 01',
    });
    expect(hits[0]?.code).toBe('MOIL 4T2050 01');
    const words = await m.call<unknown, { description: string }[]>('items_search', {
      query: 'chain disc',
    });
    expect(words.some((h) => /Discover/.test(h.description))).toBe(true);
  });

  it('never hands out references into the database', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    const a = await m.call<unknown, { business_name: string }>('company_get', {});
    a.business_name = 'Changed';
    expect(
      (await m.call<unknown, { business_name: string }>('company_get', {})).business_name,
    ).toBe('Sumudu Motor Spares');
  });

  it('dashboard tiles differ by role and hide profit without the permission', async () => {
    const owner = mock();
    await login(owner, 'OWNER', '1111');
    const od = await owner.call<unknown, { tiles: { key: string }[] }>('dashboard_get', {});
    expect(od.tiles.map((t) => t.key)).toContain('gross_profit');
    const cashier = mock();
    await login(cashier, 'CASH', '3333');
    const cd = await cashier.call<unknown, { tiles: { key: string }[] }>('dashboard_get', {});
    expect(cd.tiles.map((t) => t.key)).toEqual(['sales_today', 'receipts_today', 'parked_drafts']);
  });

  it('commands not built yet answer NOT_FOUND instead of crashing', async () => {
    const m = mock();
    await login(m, 'OWNER', '1111');
    expect((await rejection(m.call('users_get', {}))).code).toBe('NOT_FOUND');
  });

  it('f01_fr_007_approval_needs_a_holder_of_the_permission', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const req = { action: 'sales.invoice.price_below_cost', reason: 'Regular customer' };
    expect(
      (await rejection(m.call('auth_approve', { ...req, approver_code: 'STORE', secret: '4444' })))
        .code,
    ).toBe('FORBIDDEN');
    expect(
      (await rejection(m.call('auth_approve', { ...req, approver_code: 'MGR', secret: '0000' })))
        .code,
    ).toBe('AUTH_INVALID');
    const ok = await m.call<unknown, { approval_token: string }>('auth_approve', {
      ...req,
      approver_code: 'MGR',
      secret: '2222',
    });
    expect(ok.approval_token).toBeTruthy();
  });

  it('f01_fr_007_last_cost_approval_names_one_item', async () => {
    const m = mock();
    await login(m, 'CASH', '3333');
    const req = {
      action: 'items.last_cost.approve',
      approver_code: 'OWNER',
      secret: '1111',
      reason: 'Supplier price up',
    };
    // Only the Owner holds it, and the approval must name the item it is for.
    expect((await rejection(m.call('auth_approve', req))).code).toBe('VALIDATION');
    // The entity type and id go together.
    expect((await rejection(m.call('auth_approve', { ...req, entity_type: 'item' }))).code).toBe(
      'VALIDATION',
    );
    expect((await rejection(m.call('auth_approve', { ...req, entity_id: 7 }))).code).toBe(
      'VALIDATION',
    );
    const bound = await m.call<unknown, { approval_token: string }>('auth_approve', {
      ...req,
      entity_type: 'item',
      entity_id: 7,
    });
    expect(bound.approval_token).toBeTruthy();
  });
});
