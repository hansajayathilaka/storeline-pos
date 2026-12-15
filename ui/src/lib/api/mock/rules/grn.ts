import type { Bp, Cents, GrnExtraCost, GrnLine, GrnTotals, Item, Milli } from '../../types';
import { priceFromMargin } from './rounding';

function divRoundHalfUp(numerator: number, denominator: number): number {
  if (denominator === 0) return 0;
  const sign = numerator < 0 ? -1 : 1;
  return sign * Math.floor((Math.abs(numerator) + denominator / 2) / denominator);
}

/** F13-BR-001: unit cost = supplier price × (1 − discount %), rounded to cents. */
export function unitCostOf(supplierPrice: Cents, discountBp: Bp): Cents {
  return divRoundHalfUp(supplierPrice * (10000 - discountBp), 10000);
}

/** F13-BR-002/003: selling price from margin on cost; margin 0 keeps the current selling price. */
export function sellingFromMargin(cost: Cents, marginBp: Bp, currentPrice: Cents): Cents {
  return marginBp === 0 ? currentPrice : priceFromMargin(cost, marginBp);
}

export function lineValue(qty: Milli, unitCost: Cents): Cents {
  return divRoundHalfUp(qty * unitCost, 1000);
}

/**
 * F13-FR-006: spread the header extra costs over the lines by value, into the landed unit cost.
 * Integer cents; the last line takes the rounding remainder.
 */
export function applyExtraCosts(lines: GrnLine[], extraCosts: GrnExtraCost[]): GrnLine[] {
  const extraTotal = extraCosts.reduce((a, e) => a + e.amount, 0);
  const net = lines.reduce((a, l) => a + l.value, 0);
  if (extraTotal <= 0 || net <= 0) {
    return lines.map((l) => ({ ...l, landed_unit_cost: l.unit_cost }));
  }
  let assigned = 0;
  return lines.map((l, i) => {
    const share =
      i === lines.length - 1 ? extraTotal - assigned : divRoundHalfUp(extraTotal * l.value, net);
    assigned += share;
    const perUnit = l.qty !== 0 ? divRoundHalfUp(share * 1000, l.qty) : 0;
    return { ...l, landed_unit_cost: l.unit_cost + perUnit };
  });
}

/** Recompute the derived line fields from the four editable inputs. */
export function normaliseGrnLine(line: GrnLine, item: Item | undefined): GrnLine {
  const unit_cost = unitCostOf(line.supplier_price ?? 0, line.discount_bp ?? 0);
  const previous_selling_price = line.previous_selling_price || item?.selling_price || 0;
  const selling_price = sellingFromMargin(unit_cost, line.margin_bp, previous_selling_price);
  return {
    ...line,
    item_code: item?.code ?? line.item_code,
    description: item?.description ?? line.description,
    unit: item?.unit ?? line.unit,
    unit_cost,
    landed_unit_cost: unit_cost,
    selling_price,
    previous_selling_price,
    update_price: selling_price !== previous_selling_price,
    value: lineValue(line.qty, unit_cost),
    label_qty: line.label_qty || line.qty,
  };
}

export function computeGrnTotals(lines: GrnLine[], extraCosts: GrnExtraCost[]): GrnTotals {
  const gross = lines.reduce(
    (a, l) => a + divRoundHalfUp(l.qty * (l.supplier_price ?? 0), 1000),
    0,
  );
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
