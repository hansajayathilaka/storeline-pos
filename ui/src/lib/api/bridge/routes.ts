// The bridge's route table: one entry per UI command (`CommandMap`). Every UI command is either
// mapped to real backend commands (MAPPED) or listed with the reason it is not wired (UNMAPPED).
// The compile-time check at the bottom fails the build when a UI command is in neither list.
// Nothing is sent for an unlisted or unwired command: the bridge answers NOT_IMPLEMENTED.
import type { CommandMap, ImplementedCommand } from '../types';
import type { ApiFault, Transport } from '../transport';
import type { RefEntry } from '../generated/RefEntry';
import type { RefKind } from '../generated/RefKind';
import { anyByName, activeByName, type RefCache } from './refs';
import { bridgeFault, fieldFault, send, type BackendResponse } from './backend';
import type { Empty } from '../generated/Empty';
import * as admin from './translate-admin';
import * as master from './translate-master';
import * as stock from './translate-stock';
import * as purchasing from './translate-purchasing';
import type { GrnDraft } from '../contract/purchasing';

export interface BridgeContext {
  backend: Transport;
  refs: RefCache;
  newId: () => string;
}

export type Route<C extends ImplementedCommand> = (
  ctx: BridgeContext,
  req: CommandMap[C]['req'],
) => Promise<CommandMap[C]['res']>;

/** Declares a route with its UI command, so `req` is typed from that command's `CommandMap` entry. */
function route<C extends ImplementedCommand>(_cmd: C, fn: Route<C>): Route<C> {
  return fn;
}

/** The empty request body (`{}`) for commands that take no arguments. */
const NONE = {} as Empty;

/**
 * Resolve a UI name to an id. `undefined` when the name is absent or blank; `null` when it is not in
 * the list. `activeOnly` is for writes (a new item cannot use a retired make); filters match any entry.
 */
function nameId(
  entries: RefEntry[],
  name: string | undefined,
  activeOnly = false,
): number | undefined | null {
  if (name === undefined || name.trim() === '') return undefined;
  const found = activeOnly ? activeByName(entries, name.trim()) : anyByName(entries, name.trim());
  return found?.id ?? null;
}

async function unitAllowsDecimals(ctx: BridgeContext, unit: string): Promise<boolean> {
  const units = await ctx.refs.entries('UNIT');
  return units.find((u) => u.code === unit)?.allows_decimal ?? false;
}

async function refEntries(ctx: BridgeContext, kind: RefKind): Promise<RefEntry[]> {
  return ctx.refs.entries(kind);
}

async function equivalentItems(
  ctx: BridgeContext,
  hits: BackendResponse<'items_search'>['hits'],
): Promise<Map<number, BackendResponse<'items_get'>>> {
  const ids = [...new Set(hits.flatMap((h) => h.equivalents.map((e) => e.id)))];
  const items = await Promise.all(ids.map((id) => send(ctx.backend, 'items_get', { id })));
  return new Map(items.map((i) => [i.id, i]));
}

/** The session the bridge acts in: the business date and the signed-in user. */
async function session(ctx: BridgeContext) {
  return send(ctx.backend, 'auth_session', NONE);
}

/** Most items one stock list asks for: the backend item search returns at most 200. */
const STOCK_LIST_LIMIT = 200;

function supplierRequired(): ApiFault {
  return fieldFault('supplier_id', purchasing.NO_SUPPLIER_MESSAGE);
}

/**
 * The backend GRN id of a UI draft. A draft that has no supplier yet has no backend draft (null).
 * The first call that has a supplier creates it under the draft's own request id; later calls repeat
 * that create, which the backend answers with the stored GRN, so the id is stable.
 */
async function grnIdFor(ctx: BridgeContext, draft: GrnDraft): Promise<number | null> {
  const ref = purchasing.parseDraftId(draft.draft_id);
  if (ref === null) throw fieldFault('draft_id', 'The GRN draft is not known to the server.');
  if (ref.kind === 'backend') return ref.id;
  if (draft.supplier_id === null) return null;
  const created = await send(
    ctx.backend,
    'grn_new_draft',
    purchasing.newDraftToBackend(ref.requestId, draft.supplier_id, draft.business_date),
  );
  return created.id;
}

/** Replaces the backend draft with the UI draft (the backend keeps one draft per GRN). */
function saveDraft(
  ctx: BridgeContext,
  draft: GrnDraft,
  grnId: number,
  supplierId: number,
): Promise<BackendResponse<'grn_get'>> {
  return send(
    ctx.backend,
    'grn_save_draft',
    purchasing.saveRequestFromDraft(draft, grnId, supplierId),
  );
}

/**
 * Commands the bridge translates to the real backend. Each entry is one UI command.
 */
export const MAPPED = {
  // F01 — session and login
  auth_login: route('auth_login', async (ctx, req) => {
    ctx.refs.clear();
    const s = await send(ctx.backend, 'auth_login', {
      user_code: req.user_code,
      secret: req.secret,
    });
    return admin.sessionFromBackend(s);
  }),
  auth_logout: route('auth_logout', async (ctx) => {
    await send(ctx.backend, 'auth_logout', NONE);
    ctx.refs.clear();
    return null;
  }),
  auth_session: route('auth_session', async (ctx) =>
    admin.sessionFromBackend(await send(ctx.backend, 'auth_session', NONE)),
  ),
  auth_approve: route('auth_approve', async (ctx, req) => {
    const res = await send(ctx.backend, 'auth_approve', { ...req });
    return {
      approval_token: res.approval_token,
      approver_name: res.approver_name,
      expires_at: res.expires_at,
    };
  }),

  // F01 — users and roles
  users_list: route('users_list', async (ctx) => {
    const res = await send(ctx.backend, 'users_list', { include_inactive: true });
    return res.users.map(admin.userFromBackend);
  }),
  users_create: route('users_create', async (ctx, req) =>
    admin.userFromBackend(
      await send(ctx.backend, 'users_create', admin.usersCreateToBackend(req, ctx.newId)),
    ),
  ),
  users_update: route('users_update', async (ctx, req) =>
    admin.userFromBackend(await send(ctx.backend, 'users_update', admin.usersUpdateToBackend(req))),
  ),
  users_deactivate: route('users_deactivate', async (ctx, req) =>
    admin.userFromBackend(await send(ctx.backend, 'users_deactivate', { id: req.id })),
  ),
  users_reset_secret: route('users_reset_secret', async (ctx, req) => {
    await send(ctx.backend, 'users_reset_secret', admin.resetSecretToBackend(req));
    return null;
  }),
  roles_list: route('roles_list', async (ctx) => {
    const res = await send(ctx.backend, 'roles_list', NONE);
    return res.roles.map(admin.roleFromBackend);
  }),
  roles_update: route('roles_update', async (ctx, req) =>
    admin.roleFromBackend(await send(ctx.backend, 'roles_update', admin.roleUpdateToBackend(req))),
  ),
  permissions_catalogue: route('permissions_catalogue', async (ctx) => {
    const res = await send(ctx.backend, 'permissions_catalogue', NONE);
    return res.permissions.map(admin.permissionFromBackend);
  }),

  // F02 — company, settings, number series, printers
  company_get: route('company_get', async (ctx) =>
    admin.companyFromBackend(await send(ctx.backend, 'company_get', NONE)),
  ),
  company_update: route('company_update', async (ctx, req) =>
    admin.companyFromBackend(await send(ctx.backend, 'company_update', { ...req })),
  ),
  settings_get_all: route('settings_get_all', async (ctx) => {
    const res = await send(ctx.backend, 'settings_get_all', NONE);
    return res.settings.map(admin.settingFromBackend);
  }),
  settings_update: route('settings_update', async (ctx, req) => {
    const res = await send(ctx.backend, 'settings_update', { values: req.values });
    return res.settings.map(admin.settingFromBackend);
  }),
  number_series_list: route('number_series_list', async (ctx) => {
    const res = await send(ctx.backend, 'number_series_list', NONE);
    return res.series.map(admin.numberSeriesFromBackend);
  }),
  number_series_update: route('number_series_update', async (ctx, req) =>
    admin.numberSeriesFromBackend(
      await send(ctx.backend, 'number_series_update', admin.numberSeriesUpdateToBackend(req)),
    ),
  ),
  printer_profiles_list: route('printer_profiles_list', async (ctx) => {
    const res = await send(ctx.backend, 'printer_profiles_list', NONE);
    return res.profiles.map(admin.printerProfileFromBackend);
  }),

  // F21 — audit
  audit_search: route('audit_search', async (ctx, req) =>
    admin.auditPageFromBackend(
      await send(ctx.backend, 'audit_search', admin.auditSearchToBackend(req)),
    ),
  ),

  // F03 — reference lists (the UI gets one composite; the backend returns one kind per call)
  refdata_list: route('refdata_list', async (ctx) => {
    const [makes, categories, vehicleModels, banks, units] = await Promise.all([
      refEntries(ctx, 'MAKE'),
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'VEHICLE_MODEL'),
      refEntries(ctx, 'BANK'),
      refEntries(ctx, 'UNIT'),
    ]);
    return master.refDataFromEntries({ makes, categories, vehicleModels, banks, units });
  }),

  // F04 — items
  items_search: route('items_search', async (ctx, req) => {
    const [categories, makes, models, brands] = await Promise.all([
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'MAKE'),
      refEntries(ctx, 'VEHICLE_MODEL'),
      refEntries(ctx, 'VEHICLE_BRAND'),
    ]);
    const categoryId = nameId(categories, req.category);
    const makeId = nameId(makes, req.make);
    // A vehicle filter is a model name or, failing that, a brand name.
    const vehicleText = req.vehicle?.trim() ?? '';
    const model = vehicleText === '' ? undefined : anyByName(models, vehicleText);
    const brand = vehicleText === '' || model ? undefined : anyByName(brands, vehicleText);
    const vehicleModelId = model?.id ?? undefined;
    const vehicleBrandId = brand?.id ?? undefined;
    // A filter name that matches nothing: no item can match, so no backend call.
    if (categoryId === null || makeId === null || (vehicleText !== '' && !model && !brand)) {
      return [];
    }
    const res = await send(
      ctx.backend,
      'items_search',
      master.itemsSearchToBackend(req, {
        categoryId,
        makeId,
        vehicleModelId,
        vehicleBrandId,
      }),
    );
    const equivalents = await equivalentItems(ctx, res.hits);
    return res.hits.map((h) => master.searchHitFromBackend(h, equivalents));
  }),
  items_get: route('items_get', async (ctx, req) => {
    const item = await send(ctx.backend, 'items_get', { id: req.id });
    return master.itemFromBackend(item, await unitAllowsDecimals(ctx, item.unit));
  }),
  items_card: route('items_card', async (ctx, req) => {
    const card = await send(ctx.backend, 'items_card', { id: req.id });
    return master.itemCardFromBackend(card, await unitAllowsDecimals(ctx, card.item.unit));
  }),
  items_create: route('items_create', async (ctx, req) => {
    const categoryId = nameId(await refEntries(ctx, 'CATEGORY'), req.category, true);
    if (categoryId === undefined || categoryId === null) {
      throw fieldFault('category', `The category "${req.category}" is not in the active list.`);
    }
    let makeId: number | undefined;
    if (req.make.trim() !== '') {
      const id = nameId(await refEntries(ctx, 'MAKE'), req.make, true);
      if (id === null || id === undefined)
        throw fieldFault('make', `The make "${req.make}" is not in the active list.`);
      makeId = id;
    }
    const res = await send(
      ctx.backend,
      'items_create',
      master.itemCreateToBackend(
        req,
        { categoryId, ...(makeId !== undefined ? { makeId } : {}) },
        ctx.newId,
      ),
    );
    return master.itemFromBackend(res.item, await unitAllowsDecimals(ctx, res.item.unit));
  }),
  items_update: route('items_update', async (ctx, req) => {
    const ids: master.ItemRefIds = {};
    if (req.category !== undefined && req.category.trim() !== '') {
      const id = nameId(await refEntries(ctx, 'CATEGORY'), req.category, true);
      if (id === null || id === undefined)
        throw fieldFault('category', `The category "${req.category}" is not in the active list.`);
      ids.categoryId = id;
    }
    if (req.make !== undefined && req.make.trim() !== '') {
      const id = nameId(await refEntries(ctx, 'MAKE'), req.make, true);
      if (id === null || id === undefined)
        throw fieldFault('make', `The make "${req.make}" is not in the active list.`);
      ids.makeId = id;
    }
    const res = await send(ctx.backend, 'items_update', master.itemUpdateToBackend(req, ids));
    let item = res.item;
    // The backend deactivates through its own command. `is_active: true` is ignored: the backend
    // has no reactivation yet, and the reply shows the item's real state.
    if (req.is_active === false && item.is_active) {
      item = await send(ctx.backend, 'items_deactivate', { id: item.id });
    }
    return master.itemFromBackend(item, await unitAllowsDecimals(ctx, item.unit));
  }),
  items_suggest_code: route('items_suggest_code', async (ctx, req) => {
    const categoryId = nameId(await refEntries(ctx, 'CATEGORY'), req.category, true);
    if (categoryId === null || categoryId === undefined) {
      throw fieldFault(
        'category',
        `The category "${req.category ?? ''}" is not in the active list.`,
      );
    }
    let vehicleModelId: number | undefined;
    if (req.model !== undefined && req.model.trim() !== '') {
      const id = nameId(await refEntries(ctx, 'VEHICLE_MODEL'), req.model);
      if (id === null || id === undefined)
        throw fieldFault('model', `The model "${req.model}" is not in the list.`);
      vehicleModelId = id;
    }
    const res = await send(ctx.backend, 'items_suggest_code', {
      category_id: categoryId,
      vehicle_type: req.type_letter ?? 'G',
      ...(vehicleModelId !== undefined ? { vehicle_model_id: vehicleModelId } : {}),
    });
    return { code: res.code };
  }),

  // F10 — customers
  customers_search: route('customers_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'customers_search', {
      ...(req.query.trim() !== '' ? { query: req.query.trim() } : {}),
      ...(req.group !== undefined ? { group: req.group } : {}),
      ...(req.limit !== undefined ? { limit: req.limit } : {}),
      include_inactive: false,
    });
    return res.customers.map(master.customerFromBackend);
  }),
  customers_get: route('customers_get', async (ctx, req) =>
    master.customerFromBackend(await send(ctx.backend, 'customers_get', { id: req.id })),
  ),
  customers_create: route('customers_create', async (ctx, req) => {
    const res = await send(
      ctx.backend,
      'customers_create',
      master.customerCreateToBackend(req, ctx.newId),
    );
    return master.customerFromBackend(res.customer);
  }),
  customers_update: route('customers_update', async (ctx, req) => {
    const res = await send(ctx.backend, 'customers_update', master.customerUpdateToBackend(req));
    return master.customerFromBackend(res.customer);
  }),
  customers_card: route('customers_card', async (ctx, req) =>
    master.customerCardFromBackend(await send(ctx.backend, 'customers_card', { id: req.id })),
  ),

  // F12 — suppliers
  suppliers_search: route('suppliers_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'suppliers_search', {
      ...(req.query.trim() !== '' ? { query: req.query.trim() } : {}),
      ...(req.limit !== undefined ? { limit: req.limit } : {}),
      include_inactive: false,
    });
    return res.suppliers.map(master.supplierFromBackend);
  }),
  suppliers_get: route('suppliers_get', async (ctx, req) =>
    master.supplierFromBackend(await send(ctx.backend, 'suppliers_get', { id: req.id })),
  ),
  suppliers_card: route('suppliers_card', async (ctx, req) =>
    master.supplierCardFromBackend(await send(ctx.backend, 'suppliers_card', { id: req.id })),
  ),

  // F15 — mechanics. The overview's commission figures come from each mechanic's card.
  mechanics_list: route('mechanics_list', async (ctx) => {
    const res = await send(ctx.backend, 'mechanics_search', { include_inactive: false });
    return res.mechanics.map(master.mechanicFromBackend);
  }),
  mechanics_overview: route('mechanics_overview', async (ctx) => {
    const list = await send(ctx.backend, 'mechanics_search', { include_inactive: false });
    const cards = await Promise.all(
      list.mechanics.map((m) => send(ctx.backend, 'mechanics_card', { id: m.id })),
    );
    return cards.map(master.mechanicSummaryFromCard);
  }),
  mechanics_card: route('mechanics_card', async (ctx, req) =>
    master.mechanicCardFromBackend(await send(ctx.backend, 'mechanics_card', { id: req.id })),
  ),

  // F05 — stock. The backend answers with item ids and balances; names, units and reorder levels come
  // from each item record. The item search is the only list lookup, so it caps the list (STOCK_LIST_LIMIT).
  stock_on_hand: route('stock_on_hand', async (ctx, req) => {
    const [categories, makes] = await Promise.all([
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'MAKE'),
    ]);
    const categoryId = nameId(categories, req.category);
    const makeId = nameId(makes, req.make);
    // A filter name that matches nothing: no item can match, so no call.
    if (categoryId === null || makeId === null) return [];
    const query = req.query?.trim() ?? '';
    const search = await send(ctx.backend, 'items_search', {
      ...(query !== '' ? { query } : {}),
      ...(categoryId !== undefined ? { category_id: categoryId } : {}),
      ...(makeId !== undefined ? { make_id: makeId } : {}),
      limit: STOCK_LIST_LIMIT,
    });
    if (search.hits.length === 0) return [];
    const balances = await send(ctx.backend, 'stock_on_hand', {
      item_ids: search.hits.map((h) => h.id),
    });
    const rows = await Promise.all(
      balances.on_hand.map(async (b) =>
        stock.onHandRowFromBackend(await send(ctx.backend, 'items_get', { id: b.item_id }), b),
      ),
    );
    return req.low_only ? rows.filter((r) => r.below_reorder || r.negative) : rows;
  }),
  stock_history: route('stock_history', async (ctx, req) => {
    const h = await send(ctx.backend, 'stock_history', {
      item_id: req.item_id,
      ...(req.from ? { from: req.from } : {}),
      ...(req.to ? { to: req.to } : {}),
    });
    // A GRN movement shows its GRN number (the screen opens the GRN by it).
    const grnIds = new Set<number>();
    for (const l of h.lines) {
      if (l.source_type === 'GRN' && l.source_id !== null) grnIds.add(l.source_id);
    }
    const numbers = new Map<number, string>();
    await Promise.all(
      [...grnIds].map(async (id) => {
        const grn = await send(ctx.backend, 'grn_get', { grn_id: id });
        numbers.set(id, grn.number ?? '');
      }),
    );
    return stock.historyFromBackend(h, numbers);
  }),
  stock_valuation: route('stock_valuation', async (ctx, req) => {
    const [categories, makes] = await Promise.all([
      refEntries(ctx, 'CATEGORY'),
      refEntries(ctx, 'MAKE'),
    ]);
    const categoryId = nameId(categories, req.category);
    const makeId = nameId(makes, req.make);
    if (categoryId === null || makeId === null) {
      // A filter name that matches nothing: an empty valuation, dated as asked or today.
      const asOf = req.as_of ?? (await session(ctx)).business_date;
      return { as_of: asOf, rows: [], total_qty: 0 };
    }
    const v = await send(ctx.backend, 'stock_valuation', {
      ...(req.as_of ? { as_of: req.as_of } : {}),
      ...(categoryId !== undefined ? { category_id: categoryId } : {}),
      ...(makeId !== undefined ? { make_id: makeId } : {}),
      include_zero: false,
    });
    const rows = await Promise.all(
      v.items.map(async (row) =>
        stock.valuationRowFromBackend(
          row,
          await send(ctx.backend, 'items_get', { id: row.item_id }),
        ),
      ),
    );
    return stock.valuationFromBackend(v, rows);
  }),

  // F13 — purchasing (GRN). The draft lives in the UI until it has a supplier; from then on the
  // backend keeps it (see grnIdFor). Validation and posting save the UI draft first, because the
  // backend checks and posts the stored draft.
  grn_new_draft: route('grn_new_draft', async (ctx, req) => {
    const requestId = req.client_request_id?.trim() || ctx.newId();
    const { business_date } = await session(ctx);
    return purchasing.newLocalDraft(requestId, business_date);
  }),
  grn_save_draft: route('grn_save_draft', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) throw supplierRequired();
    const [saved, me] = await Promise.all([saveDraft(ctx, draft, grnId, supplierId), session(ctx)]);
    return purchasing.savedDraftFromBackend(
      saved,
      me.user,
      draft.draft_id,
      new Date().toISOString(),
    );
  }),
  grn_calculate_line: route('grn_calculate_line', async (ctx, req) => {
    // The item's current selling price is the base of the price-change figure; the UI sends its id.
    const current =
      req.item_id === undefined
        ? undefined
        : (await send(ctx.backend, 'items_get', { id: req.item_id })).selling_price;
    const res = await send(ctx.backend, 'grn_calculate_line', {
      supplier_price: req.supplier_price,
      discount_bp: req.discount_bp,
      margin_bp: req.margin_bp,
      ...(current !== undefined ? { current_selling_price: current } : {}),
    });
    return { unit_cost: res.unit_cost, selling_price: res.selling_price, margin_bp: res.margin_bp };
  }),
  grn_validate: route('grn_validate', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) return purchasing.noSupplierValidation(draft);
    const saved = await saveDraft(ctx, draft, grnId, supplierId);
    const res = await send(ctx.backend, 'grn_validate', { grn_id: grnId });
    return purchasing.validateFromBackend(saved, res);
  }),
  grn_post: route('grn_post', async (ctx, req) => {
    const { draft } = req;
    const grnId = await grnIdFor(ctx, draft);
    const supplierId = draft.supplier_id;
    if (grnId === null || supplierId === null) throw supplierRequired();
    // A draft that is already posted (a retry after a lost reply) is not saved again: the same request
    // id then gets the stored result from the backend. Warnings are never acknowledged here; the
    // screen sends the keys the user confirmed.
    const current = await send(ctx.backend, 'grn_get', { grn_id: grnId });
    if (current.status === 'DRAFT') await saveDraft(ctx, draft, grnId, supplierId);
    const res = await send(ctx.backend, 'grn_post', {
      client_request_id: req.client_request_id,
      grn_id: grnId,
      acknowledged_warnings: req.acknowledged_warnings,
    });
    return purchasing.grnFromBackend(res.grn);
  }),
  grn_get: route('grn_get', async (ctx, req) => {
    if (req.id !== undefined) {
      return purchasing.grnFromBackend(await send(ctx.backend, 'grn_get', { grn_id: req.id }));
    }
    const number = req.number?.trim() ?? '';
    if (number === '') throw fieldFault('id', 'Give the GRN id or its number.');
    // The backend has no lookup by number: search by it and take the exact match.
    const found = await send(ctx.backend, 'grn_search', { query: number, limit: 50 });
    const hit = found.rows.find((r) => r.number === number);
    if (!hit) throw bridgeFault('NOT_FOUND', `No GRN is numbered ${number}.`);
    return purchasing.grnFromBackend(await send(ctx.backend, 'grn_get', { grn_id: hit.id }));
  }),
  grn_search: route('grn_search', async (ctx, req) => {
    const res = await send(ctx.backend, 'grn_search', purchasing.searchToBackend(req));
    // A draft row carries its full draft, so the list can resume it.
    return Promise.all(
      res.rows.map(async (row) => {
        if (row.status !== 'DRAFT') return purchasing.listRowFromBackend(row);
        const draft = await send(ctx.backend, 'grn_get', { grn_id: row.id });
        return purchasing.listRowFromBackend(row, purchasing.grnDraftFromBackend(draft));
      }),
    );
  }),
  grn_print: route('grn_print', async (ctx, req) => {
    const [doc, grn] = await Promise.all([
      send(ctx.backend, 'grn_print', { grn_id: req.grn_id }),
      send(ctx.backend, 'grn_get', { grn_id: req.grn_id }),
    ]);
    return purchasing.printPreviewFromBackend(
      doc,
      req.grn_id,
      grn.number ?? '',
      req.kind ?? 'DOT_MATRIX',
    );
  }),
} satisfies Partial<RouteTable>;

type RouteTable = { [C in ImplementedCommand]: Route<C> };

/**
 * UI commands with no translation yet, and why. The backend command that would serve them is
 * named where one exists; the UI payload for it is not translated in this slice.
 */
export const UNMAPPED = {
  // F06 sales (backend: sales_invoice_*; the UI invoice model differs)
  sales_invoice_new_draft:
    'F06 sales invoicing: the UI invoice model is not translated yet (backend sales_invoice_new_draft).',
  sales_invoice_save_draft:
    'F06 sales invoicing: not translated yet (backend sales_invoice_save_draft).',
  sales_invoice_list_drafts:
    'F06 sales invoicing: not translated yet (backend sales_invoice_list_drafts).',
  sales_invoice_validate:
    'F06 sales invoicing: not translated yet (backend sales_invoice_validate).',
  sales_invoice_post: 'F06 sales invoicing: not translated yet (backend sales_invoice_post).',
  sales_invoice_get: 'F06 sales invoicing: not translated yet (backend sales_invoice_get).',
  sales_invoice_search: 'F06 sales invoicing: not translated yet (backend sales_invoice_search).',
  sales_invoice_void: 'F06 sales invoicing: not translated yet (backend sales_invoice_void).',
  sales_invoice_print:
    'F06 sales invoicing: printing not translated yet (backend sales_invoice_print).',
  sales_day_summary: 'F06 day summary: not translated yet (backend sales_day_summary).',
  cash_up_create: 'F06 cash-up: no backend cash-up command in this build.',
  cash_up_post: 'F06 cash-up: no backend cash-up command in this build.',
  // F07 sales returns (backend: sales_return_*)
  sales_return_from_invoice:
    'F07 sales returns: not translated yet (backend sales_return_from_invoice).',
  sales_return_validate: 'F07 sales returns: not translated yet (backend sales_return_validate).',
  sales_return_post: 'F07 sales returns: not translated yet (backend sales_return_post).',
  sales_return_list: 'F07 sales returns: not translated yet (backend sales_return_search).',
  // F08 quotations: no backend quotation commands
  quotation_new_draft: 'F08 quotations: no backend quotation command in this build.',
  quotation_validate: 'F08 quotations: no backend quotation command in this build.',
  quotation_save: 'F08 quotations: no backend quotation command in this build.',
  quotation_list: 'F08 quotations: no backend quotation command in this build.',
  quotation_get: 'F08 quotations: no backend quotation command in this build.',
  quotation_convert_to_invoice: 'F08 quotations: no backend quotation command in this build.',
  // F10 / F12 / F11 receivables and payables (ledgers arrive with M5)
  ar_ledger:
    'F10 receivables ledger: lands with M5 (backend ar_ledger exists; not translated yet).',
  ar_open_items:
    'F10 receivables: lands with M5 (backend ar_open_items exists; not translated yet).',
  ar_ageing:
    'F10 receivables ageing: lands with M5 (backend ar_ageing exists; not translated yet).',
  ap_ledger: 'F12 payables ledger: lands with M5 (backend ap_ledger exists; not translated yet).',
  receipt_validate: 'F10 receipts: not translated yet (backend receipt_validate).',
  receipt_post: 'F10 receipts: not translated yet (backend receipt_post).',
  // F11 cheques
  cheques_search:
    'F11 cheques: not translated yet (backend has no cheques_search; PDC register is pdc_register).',
  cheque_action:
    'F11 cheques: no backend single-action command; use cheque_clear, cheque_return, cheque_redeposit or cheque_close.',
  // F14 labels: a label job is built from a GRN first (labels_job_from_grn), and each preview or print
  // writes a job. The UI preview has no job step yet, so these stay unwired in this slice.
  label_templates_list:
    'F14 labels: the template layout is a backend JSON document, not the UI rows and columns; not translated yet.',
  labels_preview_from_grn:
    'F14 labels: needs a label job per GRN (backend labels_job_from_grn, then labels_preview); not translated yet.',
  labels_print:
    'F14 labels: needs a label job per GRN (backend labels_job_from_grn, then labels_print); not translated yet.',
  // F19 printers and templates, F18 reports
  printers_setup:
    'F19 printer set-up: not translated yet (backend printers_list_os and printer_profile_save).',
  templates_list: 'F19 document templates: not translated yet (backend document_templates_list).',
  print_preview: 'F19 print preview: not translated yet (backend print_preview).',
  dashboard_get: 'F18 dashboard: no backend dashboard command in this build.',
  report_run: 'F18 reports: no backend report command in this build.',
  report_export: 'F18 reports: no backend report command in this build.',
  report_print: 'F18 reports: no backend report command in this build.',
  report_presets_list: 'F18 reports: no backend report command in this build.',
  report_presets_save: 'F18 reports: no backend report command in this build.',
  // F20 backup (the backend has no backup command yet)
  backup_list: 'F20 backup: no backend backup command in this build.',
  backup_run: 'F20 backup: no backend backup command in this build.',
  backup_verify: 'F20 backup: no backend backup command in this build.',
  // Backend commands with no screen call yet (listed so every contract name is classified)
  users_get: 'F01 users: no screen reads one user yet (the users list covers it).',
  roles_get: 'F01 roles: no screen reads one role yet (the roles list covers it).',
  // Prototype only: the backend never has these
  proto_demo_users: 'Prototype only: not available in the real backend.',
  proto_session_get: 'Prototype only: not available in the real backend.',
} satisfies Record<string, string>;

/** Every command the bridge knows. A UI command missing from both lists is a compile error. */
type Covered = keyof typeof MAPPED | keyof typeof UNMAPPED;
type Missing = Exclude<ImplementedCommand, Covered>;
export const ROUTE_COVERAGE: [Missing] extends [never] ? true : Missing = true;

export function unmappedReason(cmd: string): string | undefined {
  return Object.hasOwn(UNMAPPED, cmd) ? UNMAPPED[cmd as keyof typeof UNMAPPED] : undefined;
}

export function isMapped(cmd: string): boolean {
  return Object.hasOwn(MAPPED, cmd);
}
