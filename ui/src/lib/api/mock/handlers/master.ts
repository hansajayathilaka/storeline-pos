import { onHandMap } from '../db';
import type {
  Customer,
  CustomerGroup,
  EquivalentHit,
  Item,
  Supplier,
  TaxStatus,
} from '../../types';
import { allWordsPrefix } from '../../../util/text';
import { rankItem } from '../rules/search';
import { vehiclesOf } from '../seed/items';
import { fail, requirePermission, requireSession, type HandlerTable } from './context';

const clampLimit = (n: number | undefined, def = 50): number =>
  Math.max(1, Math.min(n ?? def, 200));

function textRank(query: string, code: string, hay: string): number | null {
  const q = query.trim();
  if (q === '') return 3;
  if (code.toUpperCase() === q.toUpperCase()) return 0;
  if (code.toUpperCase().startsWith(q.toUpperCase())) return 1;
  return allWordsPrefix(q, `${code} ${hay}`) ? 2 : null;
}

/** The backend's vehicle filter: universal items and "all models" of the brand match too. */
function fitsModel(item: Item, modelId: number, brandId: number | null): boolean {
  return item.fitments.some(
    (f) =>
      f.is_universal || f.model_id === modelId || (f.model_id === null && f.brand_id === brandId),
  );
}

function fitsBrand(item: Item, brandId: number): boolean {
  return item.fitments.some((f) => f.is_universal || f.brand_id === brandId);
}

function nextCustomerCode(customers: Customer[], name: string): string {
  const letter = (name.trim().charAt(0) || 'X').toUpperCase();
  let max = 0;
  for (const c of customers) {
    if (c.code.startsWith(letter)) max = Math.max(max, Number(c.code.slice(1)) || 0);
  }
  return `${letter}${String(max + 1).padStart(4, '0')}`;
}

/**
 * F17-FR-004 as the backend checks it: a registered party needs its tax number, and a party that is
 * not registered carries none.
 */
export function mockPartyTax(
  status: string,
  taxNo: string,
): { tax_status: TaxStatus; tax_no: string } {
  if (status !== 'REGISTERED' && status !== 'UNREGISTERED' && status !== 'EXEMPT') {
    fail('VALIDATION', 'Choose registered, unregistered or exempt.', { field: 'tax_status' });
  }
  const no = taxNo.trim();
  if (status === 'REGISTERED' && no === '') {
    fail('VALIDATION', 'A registered party needs its tax number.', { field: 'tax_no' });
  }
  return { tax_status: status, tax_no: status === 'REGISTERED' ? no : '' };
}

export const masterHandlers: HandlerTable = {
  items_search(ctx, req) {
    requireSession(ctx);
    const seeCost = ctx.permissions.includes('items.view_cost');
    const onHand = onHandMap(ctx.db);
    const rows = ctx.db.items
      .filter(
        (i) =>
          i.is_active &&
          (req.category_id === undefined || i.category_id === req.category_id) &&
          (req.make_id === undefined || i.make_id === req.make_id) &&
          (req.vehicle_model_id === undefined ||
            fitsModel(
              i,
              req.vehicle_model_id,
              ctx.db.ref_entries.find(
                (e) => e.kind === 'VEHICLE_MODEL' && e.id === req.vehicle_model_id,
              )?.brand_id ?? null,
            )) &&
          (req.vehicle_brand_id === undefined || fitsBrand(i, req.vehicle_brand_id)),
      )
      .map((item) => ({
        item,
        rank: rankItem(item, req.query, vehiclesOf(item)),
        qty: onHand.get(item.id) ?? 0,
      }))
      .filter((r) => r.rank !== null && (!req.in_stock_only || r.qty > 0 || !r.item.is_stock))
      .sort((a, b) => {
        const byRank = (a.rank ?? 9) - (b.rank ?? 9);
        if (byRank !== 0) return byRank;
        const stockA = a.qty > 0 ? 0 : 1;
        const stockB = b.qty > 0 ? 0 : 1;
        return stockA - stockB || a.item.code.localeCompare(b.item.code);
      })
      .slice(0, clampLimit(req.limit));

    const hit = (item: Item, qty: number) => ({
      id: item.id,
      code: item.code,
      description: item.description,
      make: item.make,
      vehicles: vehiclesOf(item),
      bin_location: item.bin_location,
      on_hand: qty,
      selling_price: item.selling_price,
      ...(seeCost ? { last_cost: item.last_cost } : {}),
    });

    const byId = new Map(ctx.db.items.map((i) => [i.id, i]));
    return rows.map(({ item, qty }) => {
      const equivalents: EquivalentHit[] = item.equivalent_ids
        .map((id) => byId.get(id))
        .filter((x): x is Item => x !== undefined && x.is_active)
        .map((eq) => ({
          id: eq.id,
          code: eq.code,
          description: eq.description,
          on_hand: onHand.get(eq.id) ?? 0,
          selling_price: eq.selling_price,
          bin_location: eq.bin_location,
        }));
      return { ...hit(item, qty), ...(equivalents.length > 0 ? { equivalents } : {}) };
    });
  },

  items_get(ctx, req) {
    requireSession(ctx);
    const item = ctx.db.items.find((i) => i.id === req.id);
    if (!item) fail('NOT_FOUND', 'That item no longer exists.');
    // F04-AC-004: cost and margin are withheld without items.view_cost.
    if (ctx.permissions.includes('items.view_cost')) return structuredClone(item);
    return { ...structuredClone(item), last_cost: 0, margin_bp: 0, last_supplier_discount_bp: 0 };
  },

  customers_search(ctx, req) {
    requireSession(ctx);
    return ctx.db.customers
      .filter((c) => c.is_active && (req.group === undefined || c.group === req.group))
      .map((c) => ({
        c,
        rank: textRank(req.query, c.code, `${c.name} ${c.city} ${c.mobile} ${c.phone}`),
      }))
      .filter((r): r is { c: Customer; rank: number } => r.rank !== null)
      .sort((a, b) => a.rank - b.rank || a.c.name.localeCompare(b.c.name))
      .slice(0, clampLimit(req.limit))
      .map((r) => structuredClone(r.c));
  },

  customers_get(ctx, req) {
    requireSession(ctx);
    const c = ctx.db.customers.find((x) => x.id === req.id);
    if (!c) fail('NOT_FOUND', 'That customer no longer exists.');
    return structuredClone(c);
  },

  customers_create(ctx, req) {
    requirePermission(ctx, 'customers.create', 'customers.edit');
    const name = req.name.trim();
    if (name === '') fail('VALIDATION', 'Enter the customer name.', { field: 'name' });
    const mobile = (req.mobile ?? '').trim();
    const id = Math.max(0, ...ctx.db.customers.map((c) => c.id)) + 1;
    const customer: Customer = {
      id,
      code: nextCustomerCode(ctx.db.customers, name),
      name,
      address1: (req.address1 ?? '').trim(),
      address2: (req.address2 ?? '').trim(),
      address3: (req.address3 ?? '').trim(),
      city: (req.city ?? '').trim(),
      mobile,
      phone: (req.phone ?? '').trim(),
      group: (req.group ?? 'RETAIL') as CustomerGroup,
      credit_limit: 0,
      credit_days: 0,
      on_hold: false,
      balance: 0,
      overdue: 0,
      is_active: true,
      row_version: 1,
      ...mockPartyTax(req.tax_status ?? 'UNREGISTERED', req.tax_no ?? ''),
    };
    ctx.db.customers.push(customer);
    return structuredClone(customer);
  },

  customers_update(ctx, req) {
    requirePermission(ctx, 'customers.edit');
    const c = ctx.db.customers.find((x) => x.id === req.id);
    if (!c) fail('NOT_FOUND', 'That customer no longer exists.');
    const name = req.name.trim();
    if (name === '') fail('VALIDATION', 'Enter the customer name.', { field: 'name' });
    if (req.row_version !== undefined && req.row_version !== c.row_version) {
      fail('CONFLICT', 'This customer was changed by someone else. Reload and try again.');
    }
    const tax =
      req.tax_status !== undefined || req.tax_no !== undefined
        ? mockPartyTax(
            req.tax_status ?? c.tax_status,
            req.tax_no ?? (req.tax_status !== undefined ? '' : c.tax_no),
          )
        : null;
    c.name = name;
    if (tax) {
      c.tax_status = tax.tax_status;
      c.tax_no = tax.tax_no;
    }
    if (req.address1 !== undefined) c.address1 = req.address1.trim();
    if (req.address2 !== undefined) c.address2 = req.address2.trim();
    if (req.address3 !== undefined) c.address3 = req.address3.trim();
    if (req.city !== undefined) c.city = req.city.trim();
    if (req.mobile !== undefined) c.mobile = req.mobile.trim();
    if (req.phone !== undefined) c.phone = req.phone.trim();
    if (req.group !== undefined) c.group = req.group;
    if (req.credit_limit !== undefined) c.credit_limit = Math.max(0, req.credit_limit);
    if (req.credit_days !== undefined) c.credit_days = Math.max(0, req.credit_days);
    if (req.on_hold !== undefined) c.on_hold = req.on_hold;
    c.row_version += 1;
    return structuredClone(c);
  },

  mechanics_list(ctx) {
    requireSession(ctx);
    return structuredClone(ctx.db.mechanics.filter((m) => m.is_active));
  },

  suppliers_search(ctx, req) {
    requirePermission(ctx, 'suppliers.edit', 'stock.receive');
    return ctx.db.suppliers
      .filter((s) => s.is_active)
      .map((s) => ({ s, rank: textRank(req.query, s.code, `${s.name} ${s.city} ${s.mobile}`) }))
      .filter((r): r is { s: Supplier; rank: number } => r.rank !== null)
      .sort((a, b) => a.rank - b.rank || a.s.name.localeCompare(b.s.name))
      .slice(0, clampLimit(req.limit))
      .map((r) => structuredClone(r.s));
  },
};
