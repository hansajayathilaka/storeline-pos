import { describe, expect, it, vi } from 'vitest';
import { createApi } from '../client';
import { HttpTransport } from '../HttpTransport';
import { ApiFault } from '../transport';
import { BridgeTransport, HttpBridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendAuditEntry,
  backendCompany,
  backendCustomer,
  backendCustomerCard,
  backendItem,
  backendItemCard,
  backendItemEquivalent,
  backendMechanic,
  backendCommissionStatement,
  backendMechanicCard,
  backendPrinter,
  backendRef,
  backendRole,
  backendSearchHit,
  backendSeries,
  backendSession,
  backendSetting,
  backendSupplier,
  backendSupplierCard,
  backendUser,
  backendError,
  backendGrn,
  backendGrnExtra,
  backendGrnLine,
  backendGrnSummary,
  backendGrnTotals,
  backendStockHistory,
  backendStockHistoryLine,
  backendValuation,
  backendValuationItem,
  backendWarning,
} from './testing';
import type { GrnDraft, GrnLine } from '../contract/purchasing';

const NO_IDS = () => 'req-1';

/** A bridge over a fake backend, with a fixed request id. */
function bridgeOver(backend: FakeBackend) {
  return new BridgeTransport(backend, NO_IDS);
}

/** Reference lists for the common name resolutions. */
function withRefs(backend: FakeBackend): FakeBackend {
  return backend.on('refdata_list', (req) => {
    const lists: Record<string, ReturnType<typeof backendRef>[]> = {
      MAKE: [
        backendRef({ kind: 'MAKE', id: 1, name: 'Bajaj' }),
        backendRef({ kind: 'MAKE', id: 8, name: 'Old make', is_active: false }),
      ],
      CATEGORY: [backendRef({ kind: 'CATEGORY', id: 4, name: 'Brakes', short_code: 'BRK' })],
      VEHICLE_MODEL: [
        backendRef({
          kind: 'VEHICLE_MODEL',
          id: 30,
          name: 'Pulsar 150',
          brand_id: 2,
          brand_name: 'Bajaj',
          vehicle_type: 'M',
        }),
      ],
      VEHICLE_BRAND: [backendRef({ kind: 'VEHICLE_BRAND', id: 2, name: 'Bajaj' })],
      BANK: [backendRef({ kind: 'BANK', id: null, name: 'BOC' })],
      UNIT: [
        backendRef({
          kind: 'UNIT',
          id: null,
          code: 'Kg',
          name: 'Kg',
          allows_decimal: true,
          row_version: null,
        }),
        backendRef({
          kind: 'UNIT',
          id: null,
          code: 'Nos',
          name: 'Nos',
          allows_decimal: false,
          row_version: null,
        }),
      ],
      COUNTRY: [],
    };
    return { entries: lists[req.kind] ?? [] };
  });
}

describe('BridgeTransport: session and login (F01)', () => {
  it('auth_login sends user code and secret, and maps the session', async () => {
    const backend = new FakeBackend().on('auth_login', () => backendSession());
    const session = await bridgeOver(backend).call<unknown, unknown>('auth_login', {
      user_code: 'OWNER',
      secret: 'pw',
    });

    expect(backend.requestsFor('auth_login')).toEqual([{ user_code: 'OWNER', secret: 'pw' }]);
    expect(session).toEqual({
      token: 'tok-1',
      user: { id: 1, code: 'OWNER', full_name: 'Shop Owner', roles: ['OWNER'] },
      permissions: ['items.view', 'customers.view'],
      business_date: '2026-12-16',
      settings: { 'shop.name': 'Buddhika Motors' },
    });
  });

  it('auth_session (session restore) maps the same way and passes no body', async () => {
    const backend = new FakeBackend().on('auth_session', () => backendSession());
    const api = createApi(bridgeOver(backend));
    const s = await api.auth.restoreSession();

    expect(s.user.code).toBe('OWNER');
    expect(backend.requestsFor('auth_session')).toEqual([{}]);
  });

  it('auth_logout sends an empty body and resolves to null', async () => {
    const backend = new FakeBackend().on('auth_logout', () => ({}));
    const res = await bridgeOver(backend).call<unknown, unknown>('auth_logout', {});

    expect(res).toBeNull();
    expect(backend.requestsFor('auth_logout')).toEqual([{}]);
  });

  it('auth_approve passes the approval request through and returns the token', async () => {
    const backend = new FakeBackend().on('auth_approve', () => ({
      approval_token: 'appr-1',
      approver_name: 'Shop Owner',
      expires_at: '2026-12-16T09:02:00Z',
    }));
    const req = {
      action: 'items.last_cost.approve',
      approver_code: 'OWNER',
      secret: 'pw',
      reason: 'Supplier change',
      entity_type: 'item',
      entity_id: 5,
    };
    const res = await bridgeOver(backend).call<unknown, unknown>('auth_approve', req);

    expect(backend.requestsFor('auth_approve')).toEqual([req]);
    expect(res).toEqual({
      approval_token: 'appr-1',
      approver_name: 'Shop Owner',
      expires_at: '2026-12-16T09:02:00Z',
    });
  });
});

describe('BridgeTransport: users, roles, company, settings (F01, F02)', () => {
  it('users_list asks for all users and maps each user', async () => {
    const backend = new FakeBackend().on('users_list', () => ({ users: [backendUser()] }));
    const rows = await bridgeOver(backend).call<unknown, unknown[]>('users_list', {});

    expect(backend.requestsFor('users_list')).toEqual([{ include_inactive: true }]);
    expect(rows).toEqual([
      {
        id: 2,
        code: 'CASH1',
        full_name: 'Counter Cashier',
        role_codes: ['CASHIER'],
        is_active: true,
        last_login_at: null,
      },
    ]);
  });

  it('users_create sends a new client_request_id and maps the UI secret to the backend password', async () => {
    const backend = new FakeBackend().on('users_create', () => backendUser());
    const bridge = new BridgeTransport(backend, () => 'req-42');
    await bridge.call('users_create', {
      code: 'CASH1',
      full_name: 'Counter Cashier',
      role_codes: ['CASHIER'],
      secret: 'pw-1',
    });

    expect(backend.requestsFor('users_create')).toEqual([
      {
        client_request_id: 'req-42',
        code: 'CASH1',
        full_name: 'Counter Cashier',
        role_codes: ['CASHIER'],
        password: 'pw-1',
      },
    ]);
  });

  it('users_update omits is_active when the UI does not send it', async () => {
    const backend = new FakeBackend().on('users_update', () => backendUser());
    await bridgeOver(backend).call('users_update', {
      id: 2,
      full_name: 'Counter',
      role_codes: ['CASHIER'],
    });

    expect(backend.requestsFor('users_update')).toEqual([
      { id: 2, full_name: 'Counter', role_codes: ['CASHIER'] },
    ]);
  });

  it('users_deactivate and users_reset_secret map the id and secret', async () => {
    const backend = new FakeBackend()
      .on('users_deactivate', () => backendUser({ is_active: false }))
      .on('users_reset_secret', () => ({}));
    const bridge = bridgeOver(backend);
    const deactivated = await bridge.call<unknown, { is_active: boolean }>('users_deactivate', {
      id: 2,
    });
    const reset = await bridge.call('users_reset_secret', { id: 2, secret: 'new-pw' });

    expect(deactivated.is_active).toBe(false);
    expect(reset).toBeNull();
    expect(backend.requestsFor('users_reset_secret')).toEqual([{ id: 2, password: 'new-pw' }]);
  });

  it('roles_list unwraps the roles and maps them', async () => {
    const backend = new FakeBackend().on('roles_list', () => ({ roles: [backendRole()] }));
    const roles = await bridgeOver(backend).call<unknown, unknown[]>('roles_list', {});

    expect(roles).toEqual([
      {
        code: 'CASHIER',
        name: 'Cashier',
        permissions: ['sales.post'],
        allows_pin: true,
        idle_minutes: 15,
      },
    ]);
  });

  it('roles_update sends only the fields the UI sends', async () => {
    const backend = new FakeBackend().on('roles_update', () => backendRole());
    await bridgeOver(backend).call('roles_update', {
      code: 'CASHIER',
      permissions: ['sales.post'],
      idle_minutes: 10,
    });

    expect(backend.requestsFor('roles_update')).toEqual([
      { code: 'CASHIER', permissions: ['sales.post'], idle_minutes: 10 },
    ]);
  });

  it('permissions_catalogue maps description_key to the description the UI shows', async () => {
    const backend = new FakeBackend().on('permissions_catalogue', () => ({
      permissions: [
        {
          key: 'items.view',
          module: 'items',
          description_key: 'perm.items.view',
          is_wildcard: false,
        },
      ],
    }));
    const rows = await bridgeOver(backend).call<unknown, unknown[]>('permissions_catalogue', {});

    expect(rows).toEqual([{ key: 'items.view', module: 'items', description: 'perm.items.view' }]);
  });

  it('company_get and company_update keep the profile fields', async () => {
    const backend = new FakeBackend()
      .on('company_get', () => backendCompany())
      .on('company_update', (req) => backendCompany({ business_name: req.business_name }));
    const bridge = bridgeOver(backend);
    const got = await bridge.call<unknown, { business_name: string; row_version?: number }>(
      'company_get',
      {},
    );
    expect(got.business_name).toBe('Buddhika Motors');
    expect(got).not.toHaveProperty('row_version');

    const { row_version: _rv, ...profile } = backendCompany({ business_name: 'Renamed' });
    const updated = await bridge.call<unknown, { business_name: string }>(
      'company_update',
      profile,
    );
    expect(updated.business_name).toBe('Renamed');
    expect(backend.requestsFor('company_update')[0]).toMatchObject({ business_name: 'Renamed' });
  });

  it('settings_get_all unwraps the settings and maps description_key to description', async () => {
    const backend = new FakeBackend().on('settings_get_all', () => ({
      settings: [backendSetting({ min: 0, max: 9 })],
    }));
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'settings_get_all',
      {},
    );

    expect(rows[0]).toMatchObject({
      key: 'sales.round_to',
      type: 'enum',
      description: 'sales_round_to.description',
      options: ['NONE', 'NEAREST_RUPEE'],
      min: 0,
      max: 9,
    });
    expect(rows[0]).not.toHaveProperty('description_key');
  });

  it('settings_update sends the values and returns the refreshed settings', async () => {
    const backend = new FakeBackend().on('settings_update', () => ({
      settings: [backendSetting({ value: 'NEAREST_RUPEE' })],
    }));
    const rows = await bridgeOver(backend).call<unknown, { value: unknown }[]>('settings_update', {
      values: [{ key: 'sales.round_to', value: 'NEAREST_RUPEE' }],
    });

    expect(backend.requestsFor('settings_update')).toEqual([
      { values: [{ key: 'sales.round_to', value: 'NEAREST_RUPEE' }] },
    ]);
    expect(rows[0]?.value).toBe('NEAREST_RUPEE');
  });

  it('number_series_list unwraps the series and sets updated_at to null (the backend keeps none)', async () => {
    const backend = new FakeBackend().on('number_series_list', () => ({
      series: [backendSeries()],
    }));
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'number_series_list',
      {},
    );

    expect(rows).toEqual([
      {
        doc_type: 'SALES_INVOICE',
        prefix: 'INV',
        next_number: 42,
        padding: 5,
        yearly_reset: false,
        last_used: 41,
        updated_at: null,
      },
    ]);
  });

  it('number_series_update sends the series fields without the row version', async () => {
    const backend = new FakeBackend().on('number_series_update', () =>
      backendSeries({ next_number: 50 }),
    );
    const res = await bridgeOver(backend).call<unknown, { next_number: number }>(
      'number_series_update',
      {
        doc_type: 'SALES_INVOICE',
        prefix: 'INV',
        next_number: 50,
        padding: 5,
        yearly_reset: false,
      },
    );

    expect(backend.requestsFor('number_series_update')).toEqual([
      {
        doc_type: 'SALES_INVOICE',
        prefix: 'INV',
        next_number: 50,
        padding: 5,
        yearly_reset: false,
      },
    ]);
    expect(res.next_number).toBe(50);
  });

  it('printer_profiles_list unwraps the profiles and keeps the UI fields', async () => {
    const backend = new FakeBackend().on('printer_profiles_list', () => ({
      profiles: [backendPrinter()],
    }));
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'printer_profiles_list',
      {},
    );

    expect(rows).toEqual([
      { id: 7, name: 'Counter dot matrix', kind: 'DOT_MATRIX', columns: 80, is_default: true },
    ]);
  });
});

describe('BridgeTransport: audit (F21)', () => {
  it('audit_search passes the filter through and maps the rows', async () => {
    const backend = new FakeBackend().on('audit_search', () => ({
      rows: [backendAuditEntry(), backendAuditEntry({ id: 91, entity: null, detail: null })],
      total: 2,
      limit: 50,
      offset: 0,
    }));
    const page = await bridgeOver(backend).call<
      unknown,
      { rows: Record<string, unknown>[]; total: number }
    >('audit_search', {
      filter: { query: 'price', user_code: 'OWNER', from: '2026-12-01', to: '2026-12-16' },
      limit: 50,
      offset: 0,
    });

    expect(backend.requestsFor('audit_search')[0]).toEqual({
      filter: { query: 'price', user_code: 'OWNER', from: '2026-12-01', to: '2026-12-16' },
      limit: 50,
      offset: 0,
    });
    expect(page.total).toBe(2);
    expect(page.rows[0]).toEqual({
      id: 90,
      at: '2026-12-16T09:00:00Z',
      user_code: 'OWNER',
      action: 'items.update',
      entity: 'item',
      detail: 'Price changed',
    });
    expect(page.rows[1]).toMatchObject({ entity: '', detail: '' });
  });
});

describe('BridgeTransport: reference data and items (F03, F04)', () => {
  it('refdata_list makes one backend call per kind and builds the UI RefData', async () => {
    const backend = withRefs(new FakeBackend());
    const data = await bridgeOver(backend).call<unknown, Record<string, unknown>>(
      'refdata_list',
      {},
    );

    expect(backend.count('refdata_list')).toBe(5);
    expect(data).toEqual({
      makes: ['Bajaj'],
      categories: [{ code: 'BRK', name: 'Brakes' }],
      vehicle_models: [{ brand: 'Bajaj', model: 'Pulsar 150', kind: 'MOTORCYCLE' }],
      banks: ['BOC'],
      units: [
        { code: 'Kg', name: 'Kg', allows_decimals: true },
        { code: 'Nos', name: 'Nos', allows_decimals: false },
      ],
    });
  });

  it('items_search resolves the category name to an id, maps hits and fetches equivalents', async () => {
    const backend = withRefs(new FakeBackend())
      .on('items_search', () => ({
        hits: [backendSearchHit({ equivalents: [backendItemEquivalent()], last_cost: 30000 })],
      }))
      .on('items_get', ({ id }) =>
        backendItem({ id, code: 'BRK-0006', selling_price: 43000, bin_location: 'B-1' }),
      );
    const hits = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'items_search',
      {
        query: '  brake  ',
        limit: 20,
        category: 'Brakes',
        in_stock_only: true,
      },
    );

    expect(backend.requestsFor('items_search')[0]).toEqual({
      query: 'brake',
      limit: 20,
      in_stock_only: true,
      category_id: 4,
      include_inactive: false,
    });
    expect(backend.requestsFor('items_get')).toEqual([{ id: 6 }]);
    expect(hits[0]).toMatchObject({
      id: 5,
      code: 'BRK-0005',
      make: 'Bajaj',
      vehicles: 'Pulsar 150',
      on_hand: 3000,
      selling_price: 45000,
      last_cost: 30000,
      equivalents: [
        { id: 6, code: 'BRK-0006', on_hand: 1000, selling_price: 43000, bin_location: 'B-1' },
      ],
    });
  });

  it('items_search with a filter name that matches nothing returns no hits and makes no search call', async () => {
    const backend = withRefs(new FakeBackend()).on('items_search', () => ({ hits: [] }));
    const hits = await bridgeOver(backend).call<unknown, unknown[]>('items_search', {
      query: '',
      category: 'Not a category',
    });

    expect(hits).toEqual([]);
    expect(backend.count('items_search')).toBe(0);
  });

  it('items_search maps a brand name in the vehicle filter to the brand id', async () => {
    const backend = withRefs(new FakeBackend()).on('items_search', () => ({ hits: [] }));
    await bridgeOver(backend).call('items_search', { query: '', vehicle: 'Bajaj' });

    // "Bajaj" is a brand (VEHICLE_BRAND 2) and also a make; the vehicle filter takes the brand.
    expect(backend.requestsFor('items_search')[0]).toMatchObject({ vehicle_brand_id: 2 });
    expect(backend.requestsFor('items_search')[0]).not.toHaveProperty('vehicle_model_id');
  });

  it('items_get maps the master record and reads the unit decimal flag from the unit list', async () => {
    const backend = withRefs(new FakeBackend()).on('items_get', () => backendItem({ unit: 'Kg' }));
    const item = await bridgeOver(backend).call<unknown, Record<string, unknown>>('items_get', {
      id: 5,
    });

    expect(item).toMatchObject({
      id: 5,
      part_no: 'BP-22',
      make: 'Bajaj',
      category: 'Brakes',
      unit: 'Kg',
      unit_allows_decimals: true,
      bin_location: 'A-3',
      min_price: 40000,
      preferred_supplier_id: 9,
      barcodes: ['8901234567890'],
      equivalent_ids: [],
      fitments: [{ brand: 'Honda', model: null, is_universal: true }],
    });
  });

  it('items_card maps the card and reports cost as visible only when the backend gave a FIFO value', async () => {
    const backend = withRefs(new FakeBackend()).on('items_card', () => backendItemCard());
    const visible = await bridgeOver(backend).call<unknown, Record<string, unknown>>('items_card', {
      id: 5,
    });

    expect(visible).toMatchObject({
      on_hand: 3000,
      fifo_value: 90000,
      can_see_cost: true,
      avg_monthly_sales: 0,
      last_purchases: [],
      last_sales: [],
    });
    expect(visible.price_history).toEqual([
      {
        changed_at: '2026-12-01T08:00:00Z',
        changed_by: 'OWNER',
        field: 'selling_price',
        old_value: 42000,
        new_value: 45000,
        source: 'items_update',
      },
    ]);

    const hidden = withRefs(new FakeBackend()).on('items_card', () =>
      backendItemCard({ fifo_value: null }),
    );
    const card = await bridgeOver(hidden).call<unknown, Record<string, unknown>>('items_card', {
      id: 5,
    });
    expect(card).toMatchObject({ can_see_cost: false });
    expect(card).not.toHaveProperty('fifo_value');
  });

  it('items_create resolves category and make names, sends a request id, and omits a blank code', async () => {
    const backend = withRefs(new FakeBackend()).on('items_create', () => ({
      item: backendItem(),
      warnings: [],
    }));
    const item = await bridgeOver(backend).call<unknown, Record<string, unknown>>('items_create', {
      code: '',
      description: 'Brake pad, front',
      category: 'Brakes',
      make: 'Bajaj',
      unit: 'Nos',
      selling_price: 45000,
      reorder_level: 2000,
    });

    expect(backend.requestsFor('items_create')).toEqual([
      {
        client_request_id: 'req-1',
        description: 'Brake pad, front',
        category_id: 4,
        make_id: 1,
        unit: 'Nos',
        is_stock: true,
        fitments: [],
        acknowledged_warnings: [],
        selling_price: 45000,
        reorder_level: 2000,
      },
    ]);
    expect(item).toMatchObject({ code: 'BRK-0005' });
  });

  it('items_create with an unknown category is a VALIDATION fault on the category field, with no backend call', async () => {
    const backend = withRefs(new FakeBackend());
    const err = await bridgeOver(backend)
      .call('items_create', {
        code: 'X',
        description: 'Thing',
        category: 'Nope',
        make: '',
        unit: 'Nos',
      })
      .catch((e: unknown) => e);

    expect(err).toBeInstanceOf(ApiFault);
    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'category' } });
    expect(backend.count('items_create')).toBe(0);
  });

  it('items_create with a make that is retired is refused (only active makes can be used for a new item)', async () => {
    const backend = withRefs(new FakeBackend());
    const err = await bridgeOver(backend)
      .call('items_create', {
        code: 'X',
        description: 'Thing',
        category: 'Brakes',
        make: 'Old make',
        unit: 'Nos',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'make' } });
    expect(backend.count('items_create')).toBe(0);
  });

  it('refdata is loaded once and reused by later calls, then reloaded after logout', async () => {
    const backend = withRefs(new FakeBackend())
      .on('items_create', () => ({ item: backendItem(), warnings: [] }))
      .on('auth_logout', () => ({}));
    const bridge = bridgeOver(backend);
    const base = { description: 'Thing', unit: 'Nos', make: '', code: '' };

    // Each create loads the CATEGORY list (request) and the UNIT list (response decimals) once.
    await bridge.call('items_create', { ...base, category: 'Brakes' });
    await bridge.call('items_create', { ...base, category: 'Brakes' });
    expect(backend.count('refdata_list')).toBe(2);

    await bridge.call('auth_logout', {});
    await bridge.call('items_create', { ...base, category: 'Brakes' });
    expect(backend.count('refdata_list')).toBe(4);
  });

  it('items_update resolves names, sends the update, and deactivates only when is_active is false', async () => {
    const backend = withRefs(new FakeBackend())
      .on('items_update', () => ({ item: backendItem({ is_active: true }), warnings: [] }))
      .on('items_deactivate', () => backendItem({ is_active: false }));
    const bridge = bridgeOver(backend);

    const kept = await bridge.call<unknown, { is_active: boolean }>('items_update', {
      id: 5,
      code: 'BRK-0005',
      description: 'Brake pad, front',
      category: 'Brakes',
      make: 'Bajaj',
      unit: 'Nos',
      is_stock: true,
      is_active: true,
      row_version: 4,
    } as never);
    expect(kept.is_active).toBe(true);
    expect(backend.count('items_deactivate')).toBe(0);
    expect(backend.requestsFor('items_update')[0]).toMatchObject({
      id: 5,
      category_id: 4,
      make_id: 1,
      row_version: 4,
      acknowledged_warnings: [],
    });

    const gone = await bridge.call<unknown, { is_active: boolean }>('items_update', {
      id: 5,
      description: 'Brake pad, front',
      category: '',
      make: '',
      unit: 'Nos',
      is_stock: true,
      is_active: false,
    } as never);
    expect(gone.is_active).toBe(false);
    expect(backend.requestsFor('items_deactivate')).toEqual([{ id: 5 }]);
  });

  it('items_update does not send a min price or supplier that the UI cleared (null cannot clear in this contract)', async () => {
    const backend = withRefs(new FakeBackend()).on('items_update', () => ({
      item: backendItem(),
      warnings: [],
    }));
    await bridgeOver(backend).call('items_update', {
      id: 5,
      description: 'Brake pad',
      category: '',
      make: '',
      unit: 'Nos',
      is_stock: true,
      min_price: null,
      preferred_supplier_id: null,
    } as never);

    const sent = backend.requestsFor('items_update')[0] as Record<string, unknown>;
    expect(sent).not.toHaveProperty('min_price');
    expect(sent).not.toHaveProperty('preferred_supplier_id');
  });

  it('items_suggest_code maps the category and model names to ids and defaults the type to general', async () => {
    const backend = withRefs(new FakeBackend()).on('items_suggest_code', () => ({
      code: 'BRK-GEN-001',
    }));
    const res = await bridgeOver(backend).call<unknown, { code: string }>('items_suggest_code', {
      category: 'Brakes',
    });

    expect(res).toEqual({ code: 'BRK-GEN-001' });
    expect(backend.requestsFor('items_suggest_code')).toEqual([
      { category_id: 4, vehicle_type: 'G' },
    ]);
  });
});

describe('BridgeTransport: customers, suppliers, mechanics (F10, F12, F15)', () => {
  it('customers_search sends the query without the group when unset, and maps the list', async () => {
    const backend = new FakeBackend().on('customers_search', () => ({
      customers: [backendCustomer()],
    }));
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'customers_search',
      { query: 'nim', limit: 30 },
    );

    expect(backend.requestsFor('customers_search')).toEqual([
      { query: 'nim', limit: 30, include_inactive: false },
    ]);
    expect(rows[0]).toMatchObject({
      id: 11,
      name: 'Nimal Fernando',
      address1: '',
      city: 'Kandy',
      mobile: '0771234567',
      phone: '',
      group: 'MECHANIC',
      credit_days: 30,
      balance: 0,
      overdue: 0,
    });
  });

  it('customers_create maps the UI fields and sends a request id with no warnings acknowledged', async () => {
    const backend = new FakeBackend().on('customers_create', () => ({
      customer: backendCustomer(),
      warnings: [],
    }));
    const bridge = new BridgeTransport(backend, () => 'cust-req');
    const created = await bridge.call<unknown, { code: string }>('customers_create', {
      name: 'Nimal Fernando',
      mobile: '0771234567',
      group: 'MECHANIC',
    });

    expect(backend.requestsFor('customers_create')).toEqual([
      {
        client_request_id: 'cust-req',
        name: 'Nimal Fernando',
        mobile: '0771234567',
        group: 'MECHANIC',
        acknowledged_warnings: [],
      },
    ]);
    expect(created.code).toBe('A0011');
  });

  it('customers_update sends only the fields given and returns the customer', async () => {
    const backend = new FakeBackend().on('customers_update', () => ({
      customer: backendCustomer({ on_hold: true }),
      warnings: [],
    }));
    const res = await bridgeOver(backend).call<unknown, { on_hold: boolean }>('customers_update', {
      id: 11,
      name: 'Nimal Fernando',
      on_hold: true,
      row_version: 2,
    });

    expect(backend.requestsFor('customers_update')).toEqual([
      { id: 11, name: 'Nimal Fernando', on_hold: true, row_version: 2, acknowledged_warnings: [] },
    ]);
    expect(res.on_hold).toBe(true);
  });

  it('customers_get and customers_card map the customer, with balances as the backend gives them', async () => {
    const backend = new FakeBackend()
      .on('customers_get', () => backendCustomer())
      .on('customers_card', () =>
        backendCustomerCard({
          cheques_held: [
            {
              id: 5,
              cheque_no: '000123',
              bank_name: 'BOC',
              cheque_date: '2026-12-31',
              amount: 50000,
              status: 'PDC',
            },
          ],
          cheques_held_total: 50000,
          items_bought: [
            {
              item_id: 3,
              item_code: 'BRK-001',
              description: 'Brake pad',
              qty: 2000,
              last_unit_price: 35000,
              last_date: '2026-12-10',
              times: 2,
            },
          ],
        }),
      )
      .on('ar_open_items', () => ({ customer_id: 11, as_of: '2026-12-17', items: [], balance: 0 }))
      .on('ar_ledger', () => ({
        customer_id: 11,
        customer_name: 'Nimal Fernando',
        opening_balance: 0,
        lines: [],
        closing_balance: 0,
        balance: 0,
      }));
    const bridge = bridgeOver(backend);
    const customer = await bridge.call<unknown, { code: string }>('customers_get', { id: 11 });
    const card = await bridge.call<unknown, Record<string, unknown>>('customers_card', { id: 11 });

    expect(customer.code).toBe('A0011');
    expect(card).toMatchObject({
      credit_available: 488000,
      open_total: 12000,
      overdue_total: 0,
      as_of: '2026-12-17',
      open_items: [],
      ledger: [],
      last_invoice: null,
      last_receipt: null,
      cheques_held_total: 50000,
      cheques_held: [{ id: 5, cheque_no: '000123', bank_name: 'BOC', status: 'PDC' }],
      items_bought: [{ item_id: 3, code: 'BRK-001', qty: 2000, times: 2 }],
    });
  });

  it('suppliers_search, suppliers_get and suppliers_card map the supplier shapes', async () => {
    const backend = new FakeBackend()
      .on('suppliers_search', () => ({ suppliers: [backendSupplier()] }))
      .on('suppliers_get', () => backendSupplier())
      .on('suppliers_card', () => backendSupplierCard())
      .on('ap_open_items', () => ({ items: [], total: 0 }))
      .on('ap_ledger', () => ({
        supplier_id: 9,
        supplier_name: 'Lanka Spares',
        lines: [],
        balance: 0,
      }))
      .on('ap_ageing', () => ({ as_of: '2026-12-16', rows: [], totals: [0, 0, 0, 0, 0], total: 0 }))
      .on('grn_search', () => ({ rows: [] }));
    const bridge = bridgeOver(backend);
    const rows = await bridge.call<unknown, Record<string, unknown>[]>('suppliers_search', {
      query: 'lanka',
      limit: 200,
    });
    const supplier = await bridge.call<unknown, { name: string }>('suppliers_get', { id: 9 });
    const card = await bridge.call<unknown, Record<string, unknown>>('suppliers_card', { id: 9 });

    expect(backend.requestsFor('suppliers_search')).toEqual([
      { query: 'lanka', limit: 200, include_inactive: false },
    ]);
    expect(rows[0]).toEqual({
      id: 9,
      code: 'SUP-009',
      name: 'Lanka Spares',
      city: 'Colombo',
      mobile: '',
      terms_days: 30,
      balance: 0,
      is_active: true,
      tax_status: 'UNREGISTERED',
      tax_no: '',
    });
    expect(supplier.name).toBe('Lanka Spares');
    expect(card).toMatchObject({
      open_total: 0,
      overdue_total: 0,
      open_items: [],
      ledger: [],
      last_grn: null,
      last_payment: null,
      items_supplied: [],
    });
  });

  it('mechanics_list maps the active mechanics and uses the commission rate', async () => {
    const backend = new FakeBackend().on('mechanics_search', () => ({
      mechanics: [backendMechanic()],
    }));
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'mechanics_list',
      {},
    );

    expect(backend.requestsFor('mechanics_search')).toEqual([{ include_inactive: false }]);
    expect(rows[0]).toEqual({
      id: 21,
      code: 'MEC-021',
      name: 'Sunil Mechanic',
      garage_name: '',
      mobile: '',
      commission_bp: 500,
      is_active: true,
    });
  });

  it('mechanics_overview loads each mechanic card for the commission figures', async () => {
    const backend = new FakeBackend()
      .on('mechanics_search', () => ({
        mechanics: [backendMechanic(), backendMechanic({ id: 22, code: 'MEC-022' })],
      }))
      .on('mechanics_card', ({ id }) =>
        backendMechanicCard({
          mechanic: backendMechanic({ id, code: `MEC-0${id}` }),
          commission_earned: 1000 * id,
        }),
      );
    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'mechanics_overview',
      {},
    );

    expect(backend.count('mechanics_card')).toBe(2);
    expect(rows).toEqual([
      {
        mechanic: expect.objectContaining({ id: 21 }),
        commission_earned: 21000,
        commission_paid: 0,
        balance_due: 0,
      },
      {
        mechanic: expect.objectContaining({ id: 22 }),
        commission_earned: 22000,
        commission_paid: 0,
        balance_due: 0,
      },
    ]);
  });

  it('mechanics_card maps the card with an empty period; with no statement lines the entries are empty', async () => {
    const backend = new FakeBackend()
      .on('mechanics_card', () => backendMechanicCard({ attributed_sales: 5000 }))
      .on('commission_statement', () => backendCommissionStatement());
    const card = await bridgeOver(backend).call<unknown, Record<string, unknown>>(
      'mechanics_card',
      { id: 21 },
    );

    expect(card).toMatchObject({
      attributed_sales: 5000,
      period_from: '',
      period_to: '',
      entries: [],
    });
  });
});

describe('BridgeTransport: errors and unwired commands', () => {
  it('a backend ApiError (FORBIDDEN) reaches the screen with the same code, message and details', async () => {
    const backend = new FakeBackend().on('users_list', () => {
      throw backendError('FORBIDDEN', 'You do not have permission to manage users', {
        permission: 'users.manage',
      });
    });
    const err = await bridgeOver(backend)
      .call('users_list', {})
      .catch((e: unknown) => e);

    expect(err).toBeInstanceOf(ApiFault);
    expect(err).toMatchObject({
      code: 'FORBIDDEN',
      message: 'You do not have permission to manage users',
      details: { permission: 'users.manage' },
    });
  });

  it('a rejection that is not an ApiError becomes INTERNAL without the raw text', async () => {
    const backend = new FakeBackend().on('company_get', () => {
      throw new TypeError('Cannot read properties of undefined');
    });
    const err = await bridgeOver(backend)
      .call('company_get', {})
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'INTERNAL' });
    expect((err as Error).message).not.toContain('Cannot read');
  });

  it('an unwired UI command fails with NOT_IMPLEMENTED and the reason, and sends nothing to the backend', async () => {
    const backend = new FakeBackend();
    const err = await bridgeOver(backend)
      .call('proto_session_get', {})
      .catch((e: unknown) => e);

    expect(err).toMatchObject({
      code: 'NOT_IMPLEMENTED',
      details: { command: 'proto_session_get' },
    });
    expect((err as ApiFault).message).toMatch(/prototype/i);
    expect(backend.calls).toHaveLength(0);
  });

  it('a command name the UI does not know fails with NOT_IMPLEMENTED and sends nothing', async () => {
    const backend = new FakeBackend();
    const err = await bridgeOver(backend)
      .call('made_up_command', {})
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'NOT_IMPLEMENTED', details: { command: 'made_up_command' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('a backend-only command name is not reachable through the bridge (only UI names are routed)', async () => {
    const backend = new FakeBackend();
    const err = await bridgeOver(backend)
      .call('users_unlock', {})
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'NOT_IMPLEMENTED' });
    expect(backend.calls).toHaveLength(0);
  });

  it('prototype-only commands are NOT_IMPLEMENTED', async () => {
    const backend = new FakeBackend();
    const bridge = bridgeOver(backend);
    for (const cmd of ['proto_demo_users', 'proto_session_get']) {
      await expect(bridge.call(cmd, {})).rejects.toMatchObject({ code: 'NOT_IMPLEMENTED' });
    }
    expect(backend.calls).toHaveLength(0);
  });
});

describe('BridgeTransport: the session token', () => {
  /** A fetch stub that records the requests and answers the auth and reference calls. */
  function stubFetch() {
    const seen: { url: string; auth: string | null }[] = [];
    const fetchMock = vi.fn(async (input: RequestInfo | URL, init?: RequestInit) => {
      const url = String(input);
      const headers = new Headers(init?.headers);
      seen.push({ url, auth: headers.get('authorization') });
      const body = url.endsWith('/api/refdata_list') ? { entries: [] } : backendSession();
      return new Response(JSON.stringify(body), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    });
    vi.stubGlobal('fetch', fetchMock);
    return { seen, fetchMock };
  }

  it('the HTTP bridge sends the bearer token it was given, and clears it with null', async () => {
    const { seen } = stubFetch();
    const bridge = new HttpBridgeTransport(new HttpTransport());
    const api = createApi(bridge);

    expect(api.holdsSessionToken()).toBe(true);
    api.setToken('tok-abc');
    await api.auth.restoreSession();
    api.setToken(null);
    await api.auth.restoreSession();

    expect(seen.map((s) => s.url)).toEqual(['/api/auth_session', '/api/auth_session']);
    expect(seen[0]?.auth).toBe('Bearer tok-abc');
    expect(seen[1]?.auth).toBeNull();
    vi.unstubAllGlobals();
  });

  it('setToken on the HTTP bridge drops the cached reference lists (a new session may differ)', async () => {
    const { seen } = stubFetch();
    const bridge = new HttpBridgeTransport(new HttpTransport());
    await bridge.call('refdata_list', {});
    const before = seen.filter((s) => s.url.endsWith('/api/refdata_list')).length;
    bridge.setToken('tok-2');
    await bridge.call('refdata_list', {});

    expect(before).toBe(5);
    expect(seen.filter((s) => s.url.endsWith('/api/refdata_list'))).toHaveLength(10);
    vi.unstubAllGlobals();
  });

  it('the Tauri bridge holds no token, so the client reports that the session lives in Rust', () => {
    const api = createApi(new BridgeTransport(new FakeBackend()));

    expect(api.holdsSessionToken()).toBe(false);
  });
});

/** A UI GRN line as the grid holds it (costs unknown until the first validate). */
function uiLine(over: Partial<GrnLine> = {}): GrnLine {
  return {
    line_no: 1,
    item_id: 5,
    item_code: 'BRK-0005',
    description: 'Brake pad, front',
    unit: 'Nos',
    qty: 2000,
    supplier_price: 15000,
    discount_bp: 1000,
    unit_cost: 0,
    landed_unit_cost: 0,
    margin_bp: 2500,
    selling_price: 22000,
    previous_selling_price: 20000,
    update_price: false,
    value: 0,
    label_qty: 2000,
    ...over,
  };
}

/** A UI GRN draft for supplier 3, with one line and the given draft id. */
function uiDraft(over: Partial<GrnDraft> = {}): GrnDraft {
  return {
    draft_id: 'new-req-9',
    business_date: '2026-12-16',
    supplier_id: 3,
    supplier_name: 'Lanka Parts',
    supplier_invoice_no: 'INV-88',
    supplier_invoice_date: '2026-12-15',
    supplier_invoice_total: 27000,
    payment_type: 'CREDIT',
    extra_costs: [],
    lines: [uiLine()],
    notes: '',
    ...over,
  };
}

describe('BridgeTransport: stock (F05)', () => {
  it('stock_on_hand resolves the category and make names, reads balances and items, and maps the rows', async () => {
    const backend = withRefs(new FakeBackend())
      .on('items_search', () => ({
        hits: [backendSearchHit({ id: 5 }), backendSearchHit({ id: 6, code: 'BRK-0006' })],
      }))
      .on('stock_on_hand', () => ({
        on_hand: [
          { item_id: 5, qty: 2000, value: 27000 },
          { item_id: 6, qty: -500 },
        ],
      }))
      .on('items_get', (req) =>
        req.id === 5
          ? backendItem({ id: 5, reorder_level: 3000, reorder_qty: 5000 })
          : backendItem({ id: 6, code: 'BRK-0006', reorder_level: 0, reorder_qty: 0 }),
      );

    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'stock_on_hand',
      {
        category: 'Brakes',
        make: 'Bajaj',
      },
    );

    expect(backend.requestsFor('items_search')).toEqual([
      { category_id: 4, make_id: 1, limit: 200 },
    ]);
    expect(backend.requestsFor('stock_on_hand')).toEqual([{ item_ids: [5, 6] }]);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toMatchObject({
      item_id: 5,
      code: 'BRK-0005',
      category: 'Brakes',
      make: 'Bajaj',
      unit: 'Nos',
      on_hand: 2000,
      reorder_level: 3000,
      below_reorder: true,
      negative: false,
      fifo_value: 27000,
    });
    // No reorder level means never below it; a negative balance is flagged on its own.
    expect(rows[1]).toMatchObject({
      code: 'BRK-0006',
      on_hand: -500,
      below_reorder: false,
      negative: true,
    });
  });

  it('stock_on_hand with cost hidden leaves out the FIFO value; low_only keeps the rows below reorder or negative', async () => {
    const backend = withRefs(new FakeBackend())
      .on('items_search', () => ({
        hits: [
          backendSearchHit({ id: 5 }),
          backendSearchHit({ id: 6 }),
          backendSearchHit({ id: 7 }),
        ],
      }))
      .on('stock_on_hand', () => ({
        on_hand: [
          { item_id: 5, qty: 2000 },
          { item_id: 6, qty: 4000 },
          { item_id: 7, qty: -1 },
        ],
      }))
      .on('items_get', (req) =>
        req.id === 5
          ? backendItem({ id: 5, reorder_level: 3000 })
          : backendItem({ id: req.id ?? 0, reorder_level: 0 }),
      );

    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>(
      'stock_on_hand',
      {
        low_only: true,
      },
    );

    expect(rows.map((r) => r['item_id'])).toEqual([5, 7]);
    expect(rows[0]).not.toHaveProperty('fifo_value');
  });

  it('stock_on_hand with a filter name that matches nothing, or no items, makes no balance call', async () => {
    const unknown = withRefs(new FakeBackend());
    await expect(bridgeOver(unknown).call('stock_on_hand', { category: 'Nope' })).resolves.toEqual(
      [],
    );
    expect(unknown.count('items_search')).toBe(0);

    const none = withRefs(new FakeBackend()).on('items_search', () => ({ hits: [] }));
    await expect(bridgeOver(none).call('stock_on_hand', {})).resolves.toEqual([]);
    expect(none.count('stock_on_hand')).toBe(0);
  });

  it('stock_history sends the item and dates, maps each movement, and shows the GRN number on a GRN movement', async () => {
    const backend = new FakeBackend()
      .on('stock_history', () =>
        backendStockHistory({
          lines: [
            backendStockHistoryLine({ movement_id: 900, source_id: 7 }),
            backendStockHistoryLine({
              movement_id: 901,
              kind: 'SALE',
              qty: -1000,
              unit_cost: null,
              total_cost: null,
              running_qty: 1000,
              running_value: null,
              source_type: 'SALE',
              source_id: 12,
              party_name: null,
            }),
          ],
        }),
      )
      .on('grn_get', () => backendGrn({ id: 7, number: 'GRN-2026-0007' }));

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('stock_history', {
      item_id: 5,
      from: '2026-01-01',
      to: '2026-12-16',
    });

    expect(backend.requestsFor('stock_history')).toEqual([
      { item_id: 5, from: '2026-01-01', to: '2026-12-16' },
    ]);
    // One GRN lookup for the one GRN movement; the sale has no lookup in the bridge yet.
    expect(backend.count('grn_get')).toBe(1);
    expect(res).toMatchObject({
      item_id: 5,
      code: 'BRK-001',
      description: 'Brake pad',
      unit: 'Nos',
      opening_qty: 0,
      closing_qty: 2000,
      can_see_cost: true,
    });
    const rows = res['rows'] as Record<string, unknown>[];
    expect(rows[0]).toMatchObject({
      id: 900,
      item_id: 5,
      business_date: '2026-12-16',
      type: 'GRN',
      qty: 2000,
      unit_cost: 13500,
      source_type: 'GRN',
      source_no: 'GRN-2026-0007',
      party_name: 'Lanka Parts',
      user_code: '',
      running_balance: 2000,
      value: 27000,
    });
    expect(rows[1]).toMatchObject({
      id: 901,
      type: 'SALE',
      qty: -1000,
      unit_cost: 0,
      source_no: '',
      party_name: '',
      running_balance: 1000,
    });
    expect(rows[1]).not.toHaveProperty('value');
  });

  it('stock_history without items.view_cost reads unit cost as 0, omits values and reports cost as hidden', async () => {
    const backend = new FakeBackend()
      .on('stock_history', () =>
        backendStockHistory({
          opening_value: null,
          closing_value: null,
          lines: [
            backendStockHistoryLine({
              source_type: 'GRN',
              unit_cost: null,
              total_cost: null,
              running_value: null,
            }),
          ],
        }),
      )
      .on('grn_get', () => backendGrn({ id: 7 }));

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('stock_history', {
      item_id: 5,
    });

    expect(res['can_see_cost']).toBe(false);
    const row = (res['rows'] as Record<string, unknown>[])[0];
    expect(row).toMatchObject({ unit_cost: 0 });
    expect(row).not.toHaveProperty('value');
    // No dates given: the backend is asked for the whole history.
    expect(backend.requestsFor('stock_history')).toEqual([{ item_id: 5 }]);
  });

  it('stock_valuation resolves the names, reads each item for its category and make, and totals the quantity', async () => {
    const backend = withRefs(new FakeBackend())
      .on('stock_valuation', () =>
        backendValuation({
          as_of: '2026-12-16',
          items: [
            backendValuationItem({ item_id: 5, qty: 2000, value: 27000 }),
            backendValuationItem({ item_id: 6, item_code: 'BRK-006', qty: 1000, value: 9000 }),
          ],
          total_value: 36000,
        }),
      )
      .on('items_get', (req) =>
        backendItem({ id: req.id ?? 0, category_name: 'Brakes', make_name: 'Bajaj' }),
      );

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>(
      'stock_valuation',
      {
        as_of: '2026-12-16',
        category: 'Brakes',
        make: 'Bajaj',
      },
    );

    expect(backend.requestsFor('stock_valuation')).toEqual([
      { as_of: '2026-12-16', category_id: 4, make_id: 1, include_zero: false },
    ]);
    expect(res).toMatchObject({ as_of: '2026-12-16', total_qty: 3000, total_value: 36000 });
    expect(res['rows']).toEqual([
      {
        item_id: 5,
        code: 'BRK-001',
        description: 'Brake pad',
        category: 'Brakes',
        make: 'Bajaj',
        on_hand: 2000,
        fifo_value: 27000,
      },
      {
        item_id: 6,
        code: 'BRK-006',
        description: 'Brake pad',
        category: 'Brakes',
        make: 'Bajaj',
        on_hand: 1000,
        fifo_value: 9000,
      },
    ]);
  });

  it('stock_valuation with a filter name that matches nothing returns an empty valuation dated as the session', async () => {
    const backend = withRefs(new FakeBackend()).on('auth_session', () =>
      backendSession({ business_date: '2026-12-16' }),
    );

    const res = await bridgeOver(backend).call('stock_valuation', { category: 'Nope' });

    expect(res).toEqual({ as_of: '2026-12-16', rows: [], total_qty: 0 });
    expect(backend.count('stock_valuation')).toBe(0);
  });
});

describe('BridgeTransport: purchasing, GRN (F13)', () => {
  it('grn_new_draft makes no backend call: it returns a blank draft dated as the session, named by the request id', async () => {
    const backend = new FakeBackend().on('auth_session', () =>
      backendSession({ business_date: '2026-12-16' }),
    );

    const draft = await bridgeOver(backend).call<unknown, GrnDraft>('grn_new_draft', {
      client_request_id: 'req-9',
    });

    expect(draft).toMatchObject({
      draft_id: 'new-req-9',
      business_date: '2026-12-16',
      supplier_id: null,
      payment_type: 'CREDIT',
      lines: [],
    });
    expect(backend.sent()).toEqual(['auth_session']);
  });

  it('grn_save_draft without a supplier is a VALIDATION fault on supplier_id, and nothing is sent', async () => {
    const backend = new FakeBackend();

    const err = await bridgeOver(backend)
      .call('grn_save_draft', { draft: uiDraft({ draft_id: 'new-req-9', supplier_id: null }) })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'supplier_id' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('grn_save_draft with a supplier creates the backend draft under a prefixed request id, then saves the nested lines and extra costs', async () => {
    const saved = backendGrn({
      id: 7,
      status: 'DRAFT',
      number: null,
      posted_at: null,
      notes: null,
      supplier_invoice_date: '2026-12-15',
    });
    const backend = new FakeBackend()
      .on('auth_session', () => backendSession())
      .on('grn_new_draft', () => saved)
      .on('grn_save_draft', () => saved);

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_save_draft', {
      draft: uiDraft({
        lines: [uiLine({ supplier_price: null, discount_bp: null })],
        extra_costs: [{ description: 'Freight', amount: 500, payable_to: 'SUPPLIER' }],
      }),
    });

    expect(backend.requestsFor('grn_new_draft')).toEqual([
      { client_request_id: 'draft-req-9', supplier_id: 3, business_date: '2026-12-16' },
    ]);
    // Null cost fields (no items.view_cost) are left out, so the backend keeps the stored values.
    expect(backend.requestsFor('grn_save_draft')).toEqual([
      {
        grn_id: 7,
        supplier_id: 3,
        business_date: '2026-12-16',
        supplier_invoice_no: 'INV-88',
        supplier_invoice_date: '2026-12-15',
        supplier_invoice_total: 27000,
        payment_type: 'CREDIT',
        notes: '',
        lines: [
          {
            item_id: 5,
            qty: 2000,
            margin_bp: 2500,
            selling_price: 22000,
            update_price: false,
            label_qty: 2,
          },
        ],
        extra_costs: [{ description: 'Freight', amount: 500, payable_to: 'SUPPLIER' }],
      },
    ]);
    expect(res).toMatchObject({
      draft_id: 'new-req-9',
      owner_user_id: 1,
      owner_name: 'Shop Owner',
      draft: { draft_id: 'new-req-9', supplier_id: 3 },
    });
    expect(typeof res['updated_at']).toBe('string');
  });

  it('grn_validate on a backend draft saves it, validates it, and maps the lines, totals, warnings and errors', async () => {
    const backend = new FakeBackend()
      .on('grn_save_draft', () =>
        backendGrn({ id: 7, status: 'DRAFT', number: null, posted_at: null }),
      )
      .on('grn_validate', () => ({
        totals: backendGrnTotals({ grand_total: 27000 }),
        warnings: [backendWarning()],
        errors: [
          { field: 'qty', line_no: 1, code: 'INVALID', message: 'Quantity must be above 0' },
        ],
      }));

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_validate', {
      draft: uiDraft({ draft_id: 'grn-7' }),
    });

    expect(backend.sent()).toEqual(['grn_save_draft', 'grn_validate']);
    expect(backend.requestsFor('grn_validate')).toEqual([{ grn_id: 7 }]);
    expect(res).toMatchObject({
      lines: [
        {
          line_no: 1,
          unit_cost: 13500,
          landed_unit_cost: 13500,
          value: 27000,
          previous_selling_price: 20000,
        },
      ],
      totals: { grand_total: 27000, qty_total: 2000, item_count: 1 },
      warnings: [{ code: 'INVOICE_TOTAL_DIFFERENCE', key: 'INVOICE_TOTAL_DIFFERENCE' }],
      errors: [{ field: 'qty', line_no: 1 }],
    });
  });

  it('grn_validate with no supplier returns the supplier error and zero totals, with no backend call', async () => {
    const backend = new FakeBackend();

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_validate', {
      draft: uiDraft({ draft_id: 'new-req-9', supplier_id: null }),
    });

    expect(backend.calls).toHaveLength(0);
    expect(res).toMatchObject({
      totals: { grand_total: 0, qty_total: 2000, item_count: 1 },
      warnings: [],
      errors: [{ field: 'supplier_id', code: 'REQUIRED' }],
    });
  });

  it('grn_post saves the draft, then posts it with the acknowledged warning keys and the screen request id', async () => {
    const backend = new FakeBackend()
      .on('grn_get', () => backendGrn({ id: 7, status: 'DRAFT', number: null, posted_at: null }))
      .on('grn_save_draft', () =>
        backendGrn({ id: 7, status: 'DRAFT', number: null, posted_at: null }),
      )
      .on('grn_post', () => ({
        grn: backendGrn({ id: 7, number: 'GRN-2026-0007' }),
        journal_number: 'JV-2026-0001',
        movements: 1,
        label_lines: [],
        warnings: [],
      }));

    const grn = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_post', {
      draft: uiDraft({ draft_id: 'grn-7' }),
      acknowledged_warnings: ['INVOICE_TOTAL_DIFFERENCE'],
      client_request_id: 'req-9',
    });

    expect(backend.sent()).toEqual(['grn_get', 'grn_save_draft', 'grn_post']);
    // The post keeps the screen's request id; only the draft create is prefixed.
    expect(backend.requestsFor('grn_post')).toEqual([
      {
        client_request_id: 'req-9',
        grn_id: 7,
        acknowledged_warnings: ['INVOICE_TOTAL_DIFFERENCE'],
      },
    ]);
    expect(grn).toMatchObject({
      id: 7,
      number: 'GRN-2026-0007',
      status: 'POSTED',
      supplier_invoice_date: '2026-12-15',
      totals: { grand_total: 27000, qty_total: 2000, item_count: 1 },
    });
  });

  it('a retry of a GRN that already posted does not save it again; the same request id replays the stored result', async () => {
    const backend = new FakeBackend()
      .on('grn_get', () => backendGrn({ id: 7, status: 'POSTED' }))
      .on('grn_post', () => ({
        grn: backendGrn({ id: 7 }),
        journal_number: 'JV-2026-0001',
        movements: 1,
        label_lines: [],
        warnings: [],
      }));

    await bridgeOver(backend).call('grn_post', {
      draft: uiDraft({ draft_id: 'grn-7' }),
      acknowledged_warnings: [],
      client_request_id: 'req-9',
    });

    expect(backend.sent()).toEqual(['grn_get', 'grn_post']);
  });

  it('grn_post never acknowledges a warning itself: an unacknowledged warning comes back with its details for the screen to confirm', async () => {
    const backend = new FakeBackend()
      .on('grn_get', () => backendGrn({ id: 7, status: 'DRAFT' }))
      .on('grn_save_draft', () => backendGrn({ id: 7, status: 'DRAFT' }))
      .on('grn_post', () => {
        throw backendError('VALIDATION', 'Please acknowledge the warnings', {
          warnings: [backendWarning()],
        });
      });

    const err = await bridgeOver(backend)
      .call('grn_post', {
        draft: uiDraft({ draft_id: 'grn-7' }),
        acknowledged_warnings: [],
        client_request_id: 'req-9',
      })
      .catch((e: unknown) => e);

    expect(backend.requestsFor('grn_post')).toEqual([
      { client_request_id: 'req-9', grn_id: 7, acknowledged_warnings: [] },
    ]);
    expect(err).toMatchObject({
      code: 'VALIDATION',
      details: {
        warnings: [{ key: 'INVOICE_TOTAL_DIFFERENCE', code: 'INVOICE_TOTAL_DIFFERENCE' }],
      },
    });
  });

  it('grn_post with no supplier is a VALIDATION fault on supplier_id, and nothing is sent', async () => {
    const backend = new FakeBackend();

    const err = await bridgeOver(backend)
      .call('grn_post', {
        draft: uiDraft({ draft_id: 'new-req-9', supplier_id: null }),
        acknowledged_warnings: [],
        client_request_id: 'req-9',
      })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'supplier_id' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('an unknown draft id is a VALIDATION fault on draft_id, and nothing is sent', async () => {
    const backend = new FakeBackend();

    const err = await bridgeOver(backend)
      .call('grn_save_draft', { draft: uiDraft({ draft_id: 'bogus' }) })
      .catch((e: unknown) => e);

    expect(err).toMatchObject({ code: 'VALIDATION', details: { field: 'draft_id' } });
    expect(backend.calls).toHaveLength(0);
  });

  it('grn_get by id maps the GRN, with cost fields read as 0 where the backend hides them', async () => {
    const backend = new FakeBackend().on('grn_get', () =>
      backendGrn({
        id: 7,
        lines: [
          backendGrnLine({ supplier_price: null, discount_bp: null, unit_cost: null, value: null }),
        ],
        extra_costs: [backendGrnExtra()],
        totals: backendGrnTotals({ gross: null, grand_total: null }),
      }),
    );

    const grn = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_get', {
      id: 7,
    });

    expect(backend.requestsFor('grn_get')).toEqual([{ grn_id: 7 }]);
    expect(grn).toMatchObject({
      id: 7,
      number: 'GRN-2026-0007',
      status: 'POSTED',
      posted_at: '2026-12-16T09:00:00Z',
      extra_costs: [{ description: 'Freight', amount: 500, payable_to: 'SUPPLIER' }],
      totals: { gross: 0, grand_total: 0, qty_total: 2000, item_count: 1 },
    });
    expect((grn['lines'] as Record<string, unknown>[])[0]).toMatchObject({
      supplier_price: null,
      discount_bp: null,
      unit_cost: 0,
      value: 0,
    });
  });

  it('grn_get by number searches for it and reads the exact match; a number with no match is NOT_FOUND', async () => {
    const backend = new FakeBackend()
      .on('grn_search', () => ({
        rows: [backendGrnSummary({ id: 6, number: 'GRN-2026-0006' }), backendGrnSummary({ id: 7 })],
      }))
      .on('grn_get', () => backendGrn({ id: 7 }));

    const grn = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_get', {
      number: 'GRN-2026-0007',
    });
    expect(backend.requestsFor('grn_search')).toEqual([{ query: 'GRN-2026-0007', limit: 50 }]);
    expect(backend.requestsFor('grn_get')).toEqual([{ grn_id: 7 }]);
    expect(grn).toMatchObject({ id: 7, number: 'GRN-2026-0007' });

    const err = await bridgeOver(new FakeBackend().on('grn_search', () => ({ rows: [] })))
      .call('grn_get', { number: 'GRN-9999-0001' })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_FOUND' });
  });

  it('grn_search passes the filters through and maps a draft row with its full draft, and a posted row without one', async () => {
    const backend = new FakeBackend()
      .on('grn_search', () => ({
        rows: [
          backendGrnSummary({
            id: 8,
            number: null,
            status: 'DRAFT',
            grand_total: 0,
            line_count: 0,
          }),
          backendGrnSummary({ id: 7 }),
        ],
      }))
      .on('grn_get', () => backendGrn({ id: 8, status: 'DRAFT', number: null, lines: [] }));

    const rows = await bridgeOver(backend).call<unknown, Record<string, unknown>[]>('grn_search', {
      query: 'lanka',
      status: 'DRAFT',
      limit: 20,
    });

    expect(backend.requestsFor('grn_search')).toEqual([
      { query: 'lanka', status: 'DRAFT', limit: 20 },
    ]);
    expect(rows[0]).toMatchObject({
      id: 8,
      draft_id: 'grn-8',
      number: '',
      status: 'DRAFT',
      item_count: 0,
    });
    expect(rows[0]).toHaveProperty('draft');
    expect(rows[1]).toMatchObject({ id: 7, draft_id: null, status: 'POSTED', item_count: 1 });
    expect(rows[1]).not.toHaveProperty('draft');
  });

  it('grn_calculate_line reads the item selling price and maps the prices', async () => {
    const backend = new FakeBackend()
      .on('items_get', () => backendItem({ id: 5, selling_price: 22000 }))
      .on('grn_calculate_line', () => ({
        unit_cost: 13500,
        discount_bp: 1000,
        margin_bp: 2500,
        selling_price: 22000,
        price_change_bp: 1000,
      }));

    const res = await bridgeOver(backend).call('grn_calculate_line', {
      item_id: 5,
      supplier_price: 15000,
      discount_bp: 1000,
      margin_bp: 2500,
    });

    expect(backend.requestsFor('grn_calculate_line')).toEqual([
      { supplier_price: 15000, discount_bp: 1000, margin_bp: 2500, current_selling_price: 22000 },
    ]);
    expect(res).toEqual({ unit_cost: 13500, selling_price: 22000, margin_bp: 2500 });
  });

  it('grn_print returns the GRN text as lines with its number, a copy label for a reprint, and the widest line as columns', async () => {
    const backend = new FakeBackend()
      .on('grn_print', () => ({ content: 'GOODS RECEIVED\nLine 1\n', copy_no: 2 }))
      .on('grn_get', () => backendGrn({ id: 7, number: 'GRN-2026-0007' }));

    const res = await bridgeOver(backend).call<unknown, Record<string, unknown>>('grn_print', {
      grn_id: 7,
    });

    expect(backend.requestsFor('grn_print')).toEqual([{ grn_id: 7 }]);
    expect(res).toEqual({
      doc_type: 'GRN',
      doc_id: 7,
      doc_no: 'GRN-2026-0007',
      kind: 'DOT_MATRIX',
      columns: 14,
      title: 'Goods received note',
      copy_label: 'Copy 2',
      lines: ['GOODS RECEIVED', 'Line 1'],
      prototype: false,
    });
  });
});

describe('BridgeTransport: customer and supplier notes, write-off (F10-FR-030/031, F12-FR-030)', () => {
  const customerNote = {
    id: 40,
    number: 'CN-000001',
    kind: 'CREDIT',
    source: 'MANUAL',
    business_date: '2026-12-17',
    customer_id: 11,
    customer_name: 'Nimal Fernando',
    reason: 'Damaged goods',
    total: 5000,
    allocated_total: 5000,
    lines: [
      {
        line_no: 1,
        debit_entry_id: 3,
        doc_no: 'INV-000231',
        description: 'Damaged brake pad',
        gl_account_id: 7,
        gl_account_code: 'DISCOUNT.ALLOWED',
        amount: 5000,
      },
    ],
    journal_number: 'JE-000040',
  };

  it('customer_note_post sends the lines in order and maps the posted note', async () => {
    const backend = new FakeBackend().on('customer_note_post', () => ({ note: customerNote }));
    const res = await bridgeOver(backend).call<
      unknown,
      { note: { number: string; lines: unknown[] } }
    >('customer_note_post', {
      client_request_id: 'n-1',
      kind: 'CREDIT',
      customer_id: 11,
      reason: 'Damaged goods',
      lines: [{ description: 'Damaged brake pad', amount: 5000, debit_entry_id: 3 }],
    });

    expect(backend.requestsFor('customer_note_post')).toEqual([
      {
        client_request_id: 'n-1',
        kind: 'CREDIT',
        customer_id: 11,
        reason: 'Damaged goods',
        lines: [{ description: 'Damaged brake pad', amount: 5000, debit_entry_id: 3 }],
      },
    ]);
    expect(res.note.number).toBe('CN-000001');
    expect(res.note.lines).toMatchObject([{ line_no: 1, debit_entry_id: 3, amount: 5000 }]);
  });

  it('ar_write_off sends the threshold and the dry run, and maps the rows', async () => {
    const backend = new FakeBackend().on('ar_write_off', () => ({
      business_date: '2026-12-17',
      threshold: 2000,
      posted: false,
      rows: [
        {
          customer_id: 11,
          customer_code: 'A0011',
          customer_name: 'Nimal Fernando',
          balance: 1200,
          amount: 1200,
        },
      ],
      total: 1200,
    }));
    const res = await bridgeOver(backend).call<unknown, { rows: unknown[]; posted: boolean }>(
      'ar_write_off',
      {
        client_request_id: 'w-1',
        threshold: 2000,
        reason: 'Small balances',
        customer_ids: [],
        dry_run: true,
      },
    );

    expect(backend.requestsFor('ar_write_off')).toEqual([
      {
        client_request_id: 'w-1',
        threshold: 2000,
        reason: 'Small balances',
        customer_ids: [],
        dry_run: true,
      },
    ]);
    expect(res.posted).toBe(false);
    expect(res.rows).toHaveLength(1);
  });

  it('supplier_note_post sends no acknowledged warnings and maps the note', async () => {
    const backend = new FakeBackend().on('supplier_note_post', () => ({
      note: {
        id: 12,
        number: 'SCN-000001',
        kind: 'CREDIT',
        business_date: '2026-12-17',
        supplier_id: 9,
        supplier_name: 'Lanka Spares',
        reason: 'Supplier discount',
        total: 1000,
        lines: [
          {
            line_no: 1,
            owed_entry_id: 5,
            invoice_no: 'SI-778',
            description: 'Early payment discount',
            gl_account_id: 8,
            gl_account_code: 'DISCOUNT.RECEIVED',
            amount: 1000,
          },
        ],
        journal_number: 'JE-000041',
      },
      warnings: [],
    }));
    const res = await bridgeOver(backend).call<unknown, { note: { number: string } }>(
      'supplier_note_post',
      {
        client_request_id: 's-1',
        kind: 'CREDIT',
        supplier_id: 9,
        reason: 'Supplier discount',
        lines: [{ description: 'Early payment discount', percent_bp: 100, owed_entry_id: 5 }],
      },
    );

    expect(backend.requestsFor('supplier_note_post')).toEqual([
      expect.objectContaining({
        client_request_id: 's-1',
        supplier_id: 9,
        acknowledged_warnings: [],
        lines: [{ description: 'Early payment discount', percent_bp: 100, owed_entry_id: 5 }],
      }),
    ]);
    expect(res.note.number).toBe('SCN-000001');
  });

  it('customers_card shows the invoice and note document types under the names the screens link by', async () => {
    const backend = new FakeBackend()
      .on('customers_get', () => backendCustomer())
      .on('customers_card', () => backendCustomerCard())
      .on('ar_open_items', () => ({
        customer_id: 11,
        as_of: '2026-12-17',
        balance: 0,
        items: [
          {
            entry_id: 3,
            doc_type: 'SALE',
            doc_id: 231,
            doc_no: 'INV-000231',
            business_date: '2026-12-01',
            due_date: '2026-12-31',
            original_amount: 5000,
            open_amount: 5000,
            status: 'OPEN',
            overdue_days: 0,
          },
        ],
      }))
      .on('ar_ledger', () => ({
        customer_id: 11,
        customer_name: 'Nimal Fernando',
        opening_balance: 0,
        lines: [
          {
            entry_id: 4,
            business_date: '2026-12-17',
            doc_type: 'CUSTOMER_DEBIT_NOTE',
            doc_no: 'DN-000002',
            debit: 700,
            credit: 0,
            running_balance: 700,
          },
        ],
        closing_balance: 700,
        balance: 700,
      }));
    const card = await bridgeOver(backend).call<
      unknown,
      { open_items: { doc_type: string; id: number }[]; ledger: { doc_type: string }[] }
    >('customers_card', { id: 11 });

    expect(card.open_items).toMatchObject([{ id: 3, doc_type: 'INVOICE' }]);
    expect(card.ledger).toMatchObject([{ doc_type: 'DEBIT_NOTE' }]);
  });
});
