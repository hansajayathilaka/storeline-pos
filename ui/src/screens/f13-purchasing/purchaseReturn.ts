import type { PurchaseReturnLineDetail } from '../../lib/api/generated/PurchaseReturnLineDetail';
import type { PurchaseReturnLineInput } from '../../lib/api/generated/PurchaseReturnLineInput';

export interface WantedReturn {
  item_id: number;
  item_code: string;
  qty: number;
}

export type ReturnLines =
  | { ok: true; lines: PurchaseReturnLineInput[] }
  | { ok: false; item_code: string; returnable: number };

/**
 * Spread the quantities the user gave over the draft's lines. The draft has one line for each GRN line
 * that still has something to return, so an item received on two lines is filled in line order.
 */
export function returnLines(
  wanted: WantedReturn[],
  draft: Pick<PurchaseReturnLineDetail, 'grn_line_id' | 'item_id' | 'returnable_qty' | 'qty'>[],
): ReturnLines {
  const left = new Map<number, WantedReturn>();
  for (const w of wanted) {
    const seen = left.get(w.item_id);
    left.set(w.item_id, seen ? { ...seen, qty: seen.qty + w.qty } : { ...w });
  }
  const lines: PurchaseReturnLineInput[] = [];
  const available = new Map<number, number>();
  for (const d of draft) {
    const max = d.returnable_qty ?? d.qty;
    available.set(d.item_id, (available.get(d.item_id) ?? 0) + max);
    const want = left.get(d.item_id);
    if (!want || want.qty <= 0) continue;
    const take = Math.min(want.qty, max);
    if (take <= 0) continue;
    want.qty -= take;
    lines.push({
      ...(d.grn_line_id !== null ? { grn_line_id: d.grn_line_id } : {}),
      item_id: d.item_id,
      qty: take,
    });
  }
  for (const w of left.values()) {
    if (w.qty > 0) {
      return { ok: false, item_code: w.item_code, returnable: available.get(w.item_id) ?? 0 };
    }
  }
  return { ok: true, lines };
}
