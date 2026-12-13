import type { InvoiceDraft, InvoiceLine, InvoiceTotals, Tender } from '../../types';

/**
 * Integer half-up division (data-conventions §2). No floating point for money or quantity.
 */
export function divRoundHalfUp(numerator: number, denominator: number): number {
  if (denominator === 0) return 0;
  const sign = numerator < 0 ? -1 : 1;
  return sign * Math.floor((Math.abs(numerator) + denominator / 2) / denominator);
}

export interface LineAmounts {
  gross: number;
  discount_amount: number;
  net_unit_price: number;
  amount: number;
}

/** F06-BR-001: net unit = price − discount; amount = round(qty × net unit, 2). */
export function lineAmounts(
  line: Pick<InvoiceLine, 'qty' | 'unit_price' | 'discount_bp' | 'discount_amount'>,
): LineAmounts {
  const discount_amount =
    line.discount_amount > 0
      ? line.discount_amount
      : divRoundHalfUp(line.unit_price * line.discount_bp, 10000);
  const net_unit_price = line.unit_price - discount_amount;
  return {
    gross: divRoundHalfUp(line.qty * line.unit_price, 1000),
    discount_amount,
    net_unit_price,
    amount: divRoundHalfUp(line.qty * net_unit_price, 1000),
  };
}

export function normaliseLine(line: InvoiceLine): InvoiceLine {
  const a = lineAmounts(line);
  return {
    ...line,
    discount_amount: a.discount_amount,
    net_unit_price: a.net_unit_price,
    amount: a.amount,
  };
}

/** Invoice discount: an amount wins over a percentage (the UI sets one and clears the other). */
export function invoiceDiscountOf(
  subtotal: number,
  bp: number,
  amount: number,
): { bp: number; amount: number } {
  if (amount > 0) return { bp: 0, amount: Math.min(amount, subtotal) };
  if (bp > 0) return { bp, amount: Math.min(divRoundHalfUp(subtotal * bp, 10000), subtotal) };
  return { bp: 0, amount: 0 };
}

function tenderTotal(tenders: Tender[], kind: Tender['kind'] | null): number {
  return tenders.reduce((sum, t) => (kind === null || t.kind === kind ? sum + t.amount : sum), 0);
}

/** Totals panel (F06-FR-009). `costVisible` withholds cost/profit without items.view_cost. */
export function computeTotals(
  lines: InvoiceLine[],
  draft: Pick<InvoiceDraft, 'tenders' | 'invoice_discount_bp' | 'invoice_discount_amount'>,
  costVisible: boolean,
): InvoiceTotals {
  const gross = lines.reduce((a, l) => a + lineAmounts(l).gross, 0);
  const subtotal = lines.reduce((a, l) => a + l.amount, 0);
  const disc = invoiceDiscountOf(
    subtotal,
    draft.invoice_discount_bp,
    draft.invoice_discount_amount,
  );
  const tax_total = 0;
  const rounding = 0;
  const net_total = subtotal - disc.amount + tax_total + rounding;

  const paid_total = tenderTotal(draft.tenders, null) - tenderTotal(draft.tenders, 'ON_ACCOUNT');
  const explicitOnAccount = tenderTotal(draft.tenders, 'ON_ACCOUNT');
  // F06-FR-023 / F06-AC-003: an unpaid remainder is a balance on account, not a silent short payment.
  // Before the payment dialog has any tender, an empty draft is not yet a short payment; otherwise
  // validating after adding a line would demand an account customer before the cashier reaches F5.
  const shortfall =
    draft.tenders.length > 0 ? Math.max(0, net_total - paid_total - explicitOnAccount) : 0;
  const on_account = explicitOnAccount + shortfall;
  const change_given = Math.max(0, paid_total + explicitOnAccount - net_total);

  const totals: InvoiceTotals = {
    gross,
    line_discount_total: gross - subtotal,
    invoice_discount: disc.amount,
    tax_total,
    rounding,
    net_total,
    paid_total,
    on_account,
    change_given,
    item_count: lines.length,
    qty_total: lines.reduce((a, l) => a + l.qty, 0),
  };

  if (costVisible && lines.every((l) => l.cost_amount !== undefined)) {
    const cost_total = lines.reduce((a, l) => a + (l.cost_amount ?? 0), 0);
    const sales = net_total;
    const profit = sales - cost_total;
    totals.cost_total = cost_total;
    totals.profit = profit;
    totals.margin_bp = sales > 0 ? divRoundHalfUp(profit * 10000, sales) : 0;
  }
  return totals;
}
