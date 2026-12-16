// Pure translations for F05 stock: on-hand rows, item history and valuation. The backend answers
// with item ids and balances; names, units and reorder levels come from the item record that the
// route fetches (`items_get`). Cost is absent without `items.view_cost` (SEC-009): optional UI fields
// are left out, and the required unit cost reads as 0, the same rule the item cards use.
import type { BackendResponse } from './backend';
import type {
  StockHistoryResult,
  StockHistoryRow,
  StockOnHandRow,
  StockValuationResult,
  StockValuationRow,
} from '../contract/inventory';
import type { StockMovement } from '../contract/master';

type BItem = BackendResponse<'items_get'>;
type BBalance = BackendResponse<'stock_on_hand'>['on_hand'][number];
type BHistory = BackendResponse<'stock_history'>;
type BHistoryLine = BHistory['lines'][number];
type BValuation = BackendResponse<'stock_valuation'>;
type BValuationItem = BValuation['items'][number];

/** Below the reorder level only when a level is set: a level of 0 means "no reorder level". */
export function belowReorder(onHand: number, reorderLevel: number): boolean {
  return reorderLevel > 0 && onHand < reorderLevel;
}

export function onHandRowFromBackend(item: BItem, balance: BBalance): StockOnHandRow {
  return {
    item_id: item.id,
    code: item.code,
    description: item.description,
    category: item.category_name ?? '',
    make: item.make_name ?? '',
    unit: item.unit,
    on_hand: balance.qty,
    reorder_level: item.reorder_level,
    reorder_qty: item.reorder_qty,
    below_reorder: belowReorder(balance.qty, item.reorder_level),
    negative: balance.qty < 0,
    ...(typeof balance.value === 'number' ? { fifo_value: balance.value } : {}),
  };
}

/**
 * One movement. `source_no` is the GRN number for a GRN movement (looked up by the route); other
 * source documents have no lookup in the bridge yet, so their number is blank. `user_code` is not in
 * the backend movement, so it is blank too.
 */
export function historyRowFromBackend(
  line: BHistoryLine,
  itemId: number,
  grnNumbers: ReadonlyMap<number, string>,
): StockHistoryRow {
  const sourceNo =
    line.source_type === 'GRN' && line.source_id !== null
      ? (grnNumbers.get(line.source_id) ?? '')
      : '';
  const movement: StockMovement = {
    id: line.movement_id,
    item_id: itemId,
    business_date: line.business_date,
    // The backend movement kinds are the same ten names as the UI's (sl-domain MovementKind).
    type: line.kind as StockMovement['type'],
    qty: line.qty,
    unit_cost: line.unit_cost ?? 0,
    source_type: line.source_type,
    source_no: sourceNo,
    party_name: line.party_name ?? '',
    user_code: '',
  };
  return {
    ...movement,
    running_balance: line.running_qty,
    ...(typeof line.total_cost === 'number' ? { value: line.total_cost } : {}),
  };
}

/**
 * The item's history. `can_see_cost` is read from the value fields: the backend leaves them null
 * without `items.view_cost`, so a number means the caller may see cost.
 */
export function historyFromBackend(
  h: BHistory,
  grnNumbers: ReadonlyMap<number, string>,
): StockHistoryResult {
  return {
    item_id: h.item_id,
    code: h.item_code,
    description: h.item_description,
    unit: h.unit,
    opening_qty: h.opening_qty,
    closing_qty: h.closing_qty,
    rows: h.lines.map((l) => historyRowFromBackend(l, h.item_id, grnNumbers)),
    can_see_cost: typeof h.closing_value === 'number',
  };
}

export function valuationRowFromBackend(row: BValuationItem, item: BItem): StockValuationRow {
  return {
    item_id: row.item_id,
    code: row.item_code,
    description: row.item_description,
    category: item.category_name ?? '',
    make: item.make_name ?? '',
    on_hand: row.qty,
    ...(typeof row.value === 'number' ? { fifo_value: row.value } : {}),
  };
}

export function valuationFromBackend(
  v: BValuation,
  rows: StockValuationRow[],
): StockValuationResult {
  return {
    as_of: v.as_of,
    rows,
    total_qty: rows.reduce((sum, r) => sum + r.on_hand, 0),
    ...(typeof v.total_value === 'number' ? { total_value: v.total_value } : {}),
  };
}
