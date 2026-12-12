import { onHandMap } from '../db';
import type { Customer, Supplier } from '../../types';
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

export const masterHandlers: HandlerTable = {
  items_search(ctx, req) {
    requireSession(ctx);
    const seeCost = ctx.permissions.includes('items.view_cost');
    const onHand = onHandMap(ctx.db);
    const hits = ctx.db.items
      .filter((i) => i.is_active && (req.category === undefined || i.category === req.category))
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
    return hits.map(({ item, qty }) => ({
      id: item.id,
      code: item.code,
      description: item.description,
      make: item.make,
      vehicles: vehiclesOf(item),
      bin_location: item.bin_location,
      on_hand: qty,
      selling_price: item.selling_price,
      ...(seeCost ? { last_cost: item.last_cost } : {}),
    }));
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

  refdata_list(ctx) {
    requireSession(ctx);
    return structuredClone(ctx.db.refdata);
  },
};
