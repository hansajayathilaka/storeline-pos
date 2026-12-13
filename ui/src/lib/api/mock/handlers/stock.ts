import type {
  StockHistoryResult,
  StockHistoryRow,
  StockOnHandRow,
  StockValuationResult,
  StockValuationRow,
} from '../../types';
import { fifoValueFor, onHandAt } from '../rules/stock';
import { fail, requireSession, type Ctx, type HandlerTable } from './context';

function canSeeCost(ctx: Ctx): boolean {
  return ctx.permissions.includes('items.view_cost');
}

export const stockHandlers: HandlerTable = {
  stock_on_hand(ctx, req) {
    requireSession(ctx);
    const cost = canSeeCost(ctx);
    const q = (req.query ?? '').trim().toLowerCase();
    const rows: StockOnHandRow[] = ctx.db.items
      .filter(
        (i) =>
          i.is_active &&
          i.is_stock &&
          (req.item_ids === undefined || req.item_ids.includes(i.id)) &&
          (req.category === undefined || i.category === req.category) &&
          (req.make === undefined || i.make === req.make) &&
          (q === '' || `${i.code} ${i.description} ${i.make}`.toLowerCase().includes(q)),
      )
      .map((i) => {
        const on_hand = onHandAt(ctx.db, i.id);
        return {
          item_id: i.id,
          code: i.code,
          description: i.description,
          category: i.category,
          make: i.make,
          unit: i.unit,
          on_hand,
          reorder_level: i.reorder_level,
          reorder_qty: i.reorder_qty,
          below_reorder: on_hand <= i.reorder_level,
          negative: on_hand < 0,
          ...(cost ? { fifo_value: fifoValueFor(ctx.db, i.id) } : {}),
        };
      })
      .filter((r) => !req.low_only || r.below_reorder || r.negative)
      .sort((a, b) => Number(b.negative) - Number(a.negative) || a.code.localeCompare(b.code));
    return structuredClone(rows);
  },

  stock_history(ctx, req) {
    requireSession(ctx);
    const item = ctx.db.items.find((i) => i.id === req.item_id);
    if (!item) fail('NOT_FOUND', 'That item no longer exists.');
    const cost = canSeeCost(ctx);
    const moves = ctx.db.stock_movements
      .filter((m) => m.item_id === item.id)
      .slice()
      .sort((a, b) => a.business_date.localeCompare(b.business_date) || a.id - b.id);
    const opening_qty = moves
      .filter((m) => (req.from === undefined ? false : m.business_date < req.from))
      .reduce((a, m) => a + m.qty, 0);
    let running = opening_qty;
    const rows: StockHistoryRow[] = moves
      .filter(
        (m) =>
          (req.from === undefined || m.business_date >= req.from) &&
          (req.to === undefined || m.business_date <= req.to),
      )
      .map((m) => {
        running += m.qty;
        return {
          ...structuredClone(m),
          unit_cost: cost ? m.unit_cost : 0,
          running_balance: running,
          ...(cost ? { value: Math.round((m.qty * m.unit_cost) / 1000) } : {}),
        };
      });
    const result: StockHistoryResult = {
      item_id: item.id,
      code: item.code,
      description: item.description,
      unit: item.unit,
      opening_qty,
      closing_qty: running,
      rows,
      can_see_cost: cost,
    };
    return structuredClone(result);
  },

  stock_valuation(ctx, req) {
    requireSession(ctx);
    const cost = canSeeCost(ctx);
    const as_of = req.as_of ?? ctx.db.anchor_date;
    const rows: StockValuationRow[] = ctx.db.items
      .filter(
        (i) =>
          i.is_active &&
          i.is_stock &&
          (req.category === undefined || i.category === req.category) &&
          (req.make === undefined || i.make === req.make),
      )
      .map((i) => ({
        item_id: i.id,
        code: i.code,
        description: i.description,
        category: i.category,
        make: i.make,
        on_hand: onHandAt(ctx.db, i.id, as_of),
        ...(cost ? { fifo_value: fifoValueFor(ctx.db, i.id, as_of) } : {}),
      }))
      .sort((a, b) => a.code.localeCompare(b.code));
    const result: StockValuationResult = {
      as_of,
      rows,
      total_qty: rows.reduce((a, r) => a + r.on_hand, 0),
      ...(cost ? { total_value: rows.reduce((a, r) => a + (r.fifo_value ?? 0), 0) } : {}),
    };
    return structuredClone(result);
  },
};
