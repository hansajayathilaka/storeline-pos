import type {
  Customer,
  InvoiceDraft,
  InvoiceLine,
  Item,
  SalesInvoice,
  StockMovement,
  Tender,
} from '../../types';
import { addDays } from '../../../format/date';
import { createPrng, randInt } from '../prng';
import { computeTotals, divRoundHalfUp, normaliseLine } from '../rules/invoice';

export interface SeededInvoices {
  invoices: SalesInvoice[];
  saleMovements: StockMovement[];
  drafts: { draft_id: string; user_id: number; updated_at: string; draft: InvoiceDraft }[];
}

const CASHIER_ID = 3;
const CASHIER_CODE = 'CASH';

function isoAt(date: string, hour: number, minute: number): string {
  return new Date(
    `${date}T${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}:00+05:30`,
  ).toISOString();
}

function lineFor(item: Item, qty: number, discountBp = 0): InvoiceLine {
  const base: InvoiceLine = {
    line_no: 0,
    item_id: item.id,
    item_code: item.code,
    description: item.description,
    qty,
    unit: item.unit,
    unit_price: item.selling_price,
    discount_bp: discountBp,
    discount_amount: 0,
    net_unit_price: item.selling_price,
    amount: 0,
    cost_amount: item.is_stock ? divRoundHalfUp(qty * item.last_cost, 1000) : 0,
  };
  return normaliseLine(base);
}

/**
 * 40 posted invoices numbered INV-000191 … INV-000230 (so the next is INV-000231), 3 parked drafts.
 * All seeded invoices are fully paid (no on-account), so customer balances stay at their named fixtures.
 * Void invoices keep their number but create no stock movement.
 */
export function buildInvoices(
  items: Item[],
  customers: Customer[],
  today: string,
  openingMovements: StockMovement[] = [],
): SeededInvoices {
  const rng = createPrng(20260317);
  const remaining = new Map<number, number>();
  for (const m of openingMovements) {
    if (m.type === 'OPENING') remaining.set(m.item_id, (remaining.get(m.item_id) ?? 0) + m.qty);
  }
  for (const it of items) if (!remaining.has(it.id)) remaining.set(it.id, 0);

  const stockItems = items.filter((i) => i.is_active && i.is_stock && i.code !== 'MOIL 4T2050 01');
  const accountCustomers = customers.filter((c) => c.id !== 1 && !c.on_hold && c.is_active);

  const invoices: SalesInvoice[] = [];
  const saleMovements: StockMovement[] = [];
  let moveId = 5000;

  for (let i = 0; i < 40; i++) {
    const dayOffset = -13 + Math.floor(i / 3);
    const date = addDays(today, Math.min(0, dayOffset));
    const walkIn = i % 6 === 0;
    const customer = walkIn ? null : (accountCustomers[i % accountCustomers.length] ?? null);
    const count = 1 + randInt(rng, 0, 2);
    const lines: InvoiceLine[] = [];

    for (let n = 0; n < count; n++) {
      const candidates = stockItems.filter((it) => (remaining.get(it.id) ?? 0) >= 3000);
      const pool = candidates.length > 0 ? candidates : stockItems;
      const item = pool[randInt(rng, 0, Math.max(0, pool.length - 1))];
      if (!item) continue;
      const qty = item.unit_allows_decimals ? 1500 : randInt(rng, 1, 2) * 1000;
      const discount = i % 9 === 0 ? 500 : 0;
      const line = lineFor(item, qty, discount);
      line.line_no = lines.length + 1;
      lines.push(line);
      if (i !== 17 && i !== 33) remaining.set(item.id, (remaining.get(item.id) ?? 0) - qty);
    }
    if (lines.length === 0) continue;

    const draft: InvoiceDraft = {
      draft_id: `seed-invoice-${i + 1}`,
      business_date: date,
      customer_id: customer?.id ?? null,
      customer_name: customer?.name ?? 'Walk-in',
      customer_phone: customer?.mobile ?? '',
      salesperson_user_id: CASHIER_ID,
      mechanic_id: i % 4 === 0 ? (i % 8) + 1 : null,
      vehicle_no: i % 7 === 0 ? `WP ${String(1000 + i)}` : '',
      invoice_discount_bp: 0,
      invoice_discount_amount: 0,
      lines,
      tenders: [],
      notes: '',
    };
    const totalsNoTenders = computeTotals(lines, draft, true);
    let tenders: Tender[];
    if (i % 7 === 0) {
      tenders = [
        {
          kind: 'CHEQUE',
          amount: totalsNoTenders.net_total,
          cheque: {
            bank: 'Bank of Ceylon',
            branch: 'Kurunegala',
            cheque_no: String(400100 + i),
            cheque_date: date,
          },
        },
      ];
    } else if (i % 11 === 0) {
      tenders = [{ kind: 'CARD', amount: totalsNoTenders.net_total, reference: `POS${i}` }];
    } else {
      tenders = [{ kind: 'CASH', amount: totalsNoTenders.net_total }];
    }
    const status: SalesInvoice['status'] = i === 17 || i === 33 ? 'VOID' : 'POSTED';
    const number = `INV-${String(191 + i).padStart(6, '0')}`;
    const totals = computeTotals(lines, { ...draft, tenders }, true);
    invoices.push({
      id: i + 1,
      number,
      business_date: date,
      status,
      customer_id: draft.customer_id,
      customer_name: draft.customer_name,
      customer_phone: draft.customer_phone,
      salesperson_user_id: CASHIER_ID,
      mechanic_id: draft.mechanic_id,
      vehicle_no: draft.vehicle_no,
      invoice_discount_bp: 0,
      invoice_discount_amount: 0,
      lines,
      tenders,
      notes: '',
      totals,
      printed_count: 1,
      posted_at: isoAt(date, 9 + (i % 9), (i * 7) % 60),
      posted_by: CASHIER_CODE,
      approved_by: null,
      void_reason: status === 'VOID' ? 'Keyed in error' : null,
      client_request_id: `seed-${number}`,
    });

    if (status === 'POSTED') {
      for (const l of lines) {
        const item = items.find((it) => it.id === l.item_id);
        if (!item?.is_stock) continue;
        saleMovements.push({
          id: moveId++,
          item_id: l.item_id,
          business_date: date,
          type: 'SALE',
          qty: -l.qty,
          unit_cost: item.last_cost,
          source_type: 'INVOICE',
          source_no: number,
          party_name: draft.customer_name,
          user_code: CASHIER_CODE,
        });
      }
    }
  }

  // Three parked drafts (owned by the Cashier) with lines but no tenders yet.
  const drafts: SeededInvoices['drafts'] = [];
  const draftCustomers = [accountCustomers[0], accountCustomers[1], null];
  for (let d = 0; d < 3; d++) {
    const date = addDays(today, d === 2 ? -1 : 0);
    const customer = draftCustomers[d] ?? null;
    const picks = [
      stockItems[(d * 7 + 3) % stockItems.length],
      stockItems[(d * 11 + 9) % stockItems.length],
    ].filter((x): x is Item => x !== undefined);
    const lines = picks.map((it, n) => {
      const line = lineFor(it, 1000, 0);
      line.line_no = n + 1;
      return line;
    });
    drafts.push({
      draft_id: `seed-draft-${d + 1}`,
      user_id: CASHIER_ID,
      updated_at: isoAt(addDays(today, -1), 15 + d, 10 + d * 5),
      draft: {
        draft_id: `seed-draft-${d + 1}`,
        business_date: date,
        customer_id: customer?.id ?? null,
        customer_name: customer?.name ?? 'Walk-in',
        customer_phone: customer?.mobile ?? '',
        salesperson_user_id: CASHIER_ID,
        mechanic_id: null,
        vehicle_no: '',
        invoice_discount_bp: 0,
        invoice_discount_amount: 0,
        lines,
        tenders: [],
        notes: '',
      },
    });
  }

  return { invoices, saleMovements, drafts };
}
