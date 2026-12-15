import type {
  Grn,
  GrnDraft,
  GrnExtraCost,
  GrnLine,
  GrnTotals,
  Item,
  StockMovement,
  Supplier,
} from '../../types';
import { addDays } from '../../../format/date';
import { createPrng, randInt } from '../prng';
import { marginBpOf, priceFromMargin } from '../rules/rounding';

export interface SeededPriceChange {
  id: number;
  item_id: number;
  changed_at: string;
  changed_by: string;
  field: string;
  old_value: number;
  new_value: number;
  source: string;
}

export interface SeededGrns {
  grns: Grn[];
  drafts: { draft_id: string; user_id: number; updated_at: string; draft: GrnDraft }[];
  movements: StockMovement[];
  priceHistory: SeededPriceChange[];
}

const STOREKEEPER_ID = 4;
const STOREKEEPER_CODE = 'STORE';

/** The named fixtures must keep their opening figures; never receive these through the seed. */
const EXCLUDED = new Set(['MOIL 4T2050 01', 'MBRK PU150 02']);

function isoAt(date: string, hour: number, minute: number): string {
  return new Date(
    `${date}T${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}:00+05:30`,
  ).toISOString();
}

function roundDiv(numerator: number, denominator: number): number {
  const sign = numerator < 0 ? -1 : 1;
  return sign * Math.floor((Math.abs(numerator) + denominator / 2) / denominator);
}

function totalsOf(lines: GrnLine[], extraCosts: GrnExtraCost[]): GrnTotals {
  const gross = lines.reduce((a, l) => a + roundDiv(l.qty * (l.supplier_price ?? 0), 1000), 0);
  const net_total = lines.reduce((a, l) => a + l.value, 0);
  const extra_cost_total = extraCosts.reduce((a, e) => a + e.amount, 0);
  return {
    gross,
    discount_total: gross - net_total,
    net_total,
    extra_cost_total,
    tax_total: 0,
    grand_total: net_total + extra_cost_total,
    qty_total: lines.reduce((a, l) => a + l.qty, 0),
    item_count: lines.length,
  };
}

/**
 * F13 seed: 12 posted GRNs over the last 60 days (they add stock movements at landed cost) and
 * 3 drafts. Selling prices are re-set on a few cheap items only, so the price-range fixture holds.
 */
export function buildGrns(
  items: Item[],
  suppliers: Supplier[],
  today: string,
  moveStartId = 8000,
): SeededGrns {
  const rng = createPrng(20260410);
  const pool = items.filter((i) => i.is_active && i.is_stock && !EXCLUDED.has(i.code));
  const grns: Grn[] = [];
  const movements: StockMovement[] = [];
  const priceHistory: SeededPriceChange[] = [];
  let moveId = moveStartId;
  let historyId = 0;
  let grnNumber = 83;

  const buildLines = (count: number, date: string, grnNo: string): GrnLine[] => {
    const lines: GrnLine[] = [];
    const used = new Set<number>();
    for (let n = 0; n < count; n++) {
      let item = pool[randInt(rng, 0, pool.length - 1)];
      let guard = 0;
      while (item && used.has(item.id) && guard < 40) {
        item = pool[randInt(rng, 0, pool.length - 1)];
        guard++;
      }
      if (!item || used.has(item.id)) continue;
      used.add(item.id);
      const seq = lines.length + 1;
      const qty = item.unit_allows_decimals
        ? randInt(rng, 10, 30) * 100 + 500
        : randInt(rng, 2, 10) * 1000;
      const drift = 0.9 + rng() * 0.2;
      const newCost = Math.max(1, Math.round(item.last_cost * drift));
      const supplier_price = newCost;
      const discount_bp = 0;
      const previous_selling_price = item.selling_price;
      const update_price = newCost <= 500000 && n % 3 === 0;
      const margin_bp = update_price ? item.margin_bp : marginBpOf(newCost, item.selling_price);
      const selling_price = update_price
        ? priceFromMargin(newCost, item.margin_bp)
        : item.selling_price;
      const value = roundDiv(qty * newCost, 1000);
      lines.push({
        line_no: seq,
        item_id: item.id,
        item_code: item.code,
        description: item.description,
        unit: item.unit,
        qty,
        supplier_price,
        discount_bp,
        unit_cost: newCost,
        landed_unit_cost: newCost,
        margin_bp,
        selling_price,
        previous_selling_price,
        update_price,
        value,
        label_qty: qty,
      });
      const no = grnNo;
      if (newCost !== item.last_cost) {
        historyId += 1;
        priceHistory.push({
          id: historyId,
          item_id: item.id,
          changed_at: isoAt(date, 9, 30),
          changed_by: STOREKEEPER_CODE,
          field: 'last_cost',
          old_value: item.last_cost,
          new_value: newCost,
          source: `GRN ${no}`,
        });
        item.last_cost = newCost;
      }
      if (update_price && selling_price !== previous_selling_price) {
        historyId += 1;
        priceHistory.push({
          id: historyId,
          item_id: item.id,
          changed_at: isoAt(date, 9, 30),
          changed_by: STOREKEEPER_CODE,
          field: 'selling_price',
          old_value: previous_selling_price,
          new_value: selling_price,
          source: `GRN ${no}`,
        });
        item.selling_price = selling_price;
        item.margin_bp = marginBpOf(newCost, selling_price);
      }
    }
    return lines;
  };

  for (let i = 0; i < 12; i++) {
    const date = addDays(today, -58 + i * 5);
    const supplier = suppliers[i % suppliers.length];
    if (!supplier) continue;
    const number = `GRN-${String(grnNumber).padStart(6, '0')}`;
    grnNumber += 1;
    const lines = buildLines(2 + randInt(rng, 0, 2), date, number);
    if (lines.length === 0) continue;
    const totals = totalsOf(lines, []);
    grns.push({
      id: i + 1,
      number,
      status: 'POSTED',
      business_date: date,
      supplier_id: supplier.id,
      supplier_name: supplier.name,
      supplier_invoice_no: `SI-${String(4100 + i)}`,
      supplier_invoice_date: date,
      supplier_invoice_total: totals.grand_total,
      payment_type: 'CREDIT',
      extra_costs: [],
      lines,
      totals,
      notes: '',
      posted_at: isoAt(date, 10, (i * 7) % 60),
      posted_by: STOREKEEPER_CODE,
      client_request_id: `seed-${number}`,
    });
    for (const l of lines) {
      movements.push({
        id: moveId++,
        item_id: l.item_id,
        business_date: date,
        type: 'GRN',
        qty: l.qty,
        unit_cost: l.landed_unit_cost,
        source_type: 'GRN',
        source_no: number,
        party_name: supplier.name,
        user_code: STOREKEEPER_CODE,
      });
    }
  }

  const drafts: SeededGrns['drafts'] = [];
  for (let d = 0; d < 3; d++) {
    const supplier = suppliers[(d * 4 + 2) % suppliers.length];
    if (!supplier) continue;
    const date = addDays(today, d === 0 ? 0 : -1);
    const lines = buildLines(1 + (d % 2), date, 'DRAFT');
    const draft: GrnDraft = {
      draft_id: `seed-grn-draft-${d + 1}`,
      business_date: date,
      supplier_id: supplier.id,
      supplier_name: supplier.name,
      supplier_invoice_no: `SI-DRAFT-${d + 1}`,
      supplier_invoice_date: date,
      supplier_invoice_total: null,
      payment_type: 'CREDIT',
      extra_costs: [],
      lines,
      notes: '',
    };
    drafts.push({
      draft_id: draft.draft_id,
      user_id: STOREKEEPER_ID,
      updated_at: isoAt(date, 14 + d, 10),
      draft,
    });
  }

  return { grns, drafts, movements, priceHistory };
}
