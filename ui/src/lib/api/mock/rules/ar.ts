import type {
  AgeingBucketDef,
  ArAgeingResult,
  ArAgeingRow,
  ArEntry,
  ArOpenItem,
  ReceiptAllocationPreview,
  Ymd,
} from '../../types';
import { daysBetween } from '../../../format/date';
import type { DbState } from '../db';

/** F10-BR-003: an allocation never exceeds the open amount; same customer only. */
export function statusOf(original: number, open: number): ArOpenItem['status'] {
  if (original < 0) return open < 0 ? 'OPEN' : 'SETTLED';
  if (open <= 0) return 'SETTLED';
  return open < original ? 'PARTLY_PAID' : 'OPEN';
}

export function openItemView(item: ArOpenItem, today: Ymd): ArOpenItem {
  const overdue_days = item.open_amount > 0 ? Math.max(0, daysBetween(item.due_date, today)) : 0;
  return { ...item, status: statusOf(item.original_amount, item.open_amount), overdue_days };
}

export function nextId(rows: { id: number }[]): number {
  return Math.max(0, ...rows.map((r) => r.id)) + 1;
}

/** Recompute the stored customer balance from open items so F10-BR-001 always holds. */
export function syncCustomer(db: DbState, customerId: number, today: Ymd): void {
  const customer = db.customers.find((c) => c.id === customerId);
  if (!customer) return;
  const items = db.ar_open_items.filter((i) => i.customer_id === customerId && i.open_amount !== 0);
  customer.balance = items.reduce((a, i) => a + i.open_amount, 0);
  customer.overdue = items
    .filter((i) => i.open_amount > 0 && i.due_date < today)
    .reduce((a, i) => a + i.open_amount, 0);
}

export function openItemsFor(
  db: DbState,
  customerId: number,
  today: Ymd,
  includeSettled = false,
): ArOpenItem[] {
  return db.ar_open_items
    .filter((i) => i.customer_id === customerId && (includeSettled || i.open_amount !== 0))
    .map((i) => openItemView(i, today))
    .sort((a, b) => a.due_date.localeCompare(b.due_date) || a.id - b.id);
}

/** Ledger with a running balance (F10-FR-012). The closing balance equals the customer balance. */
export function ledgerFor(db: DbState, customerId: number, from?: Ymd, to?: Ymd): ArEntry[] {
  const rows = db.ar_entries
    .filter(
      (e) =>
        e.customer_id === customerId &&
        (from === undefined || e.business_date >= from) &&
        (to === undefined || e.business_date <= to),
    )
    .slice()
    .sort((a, b) => a.business_date.localeCompare(b.business_date) || a.id - b.id);
  let balance = 0;
  return rows.map((e) => {
    balance += e.debit - e.credit;
    return { ...e, running_balance: balance };
  });
}

/** F10-FR-021: oldest due first, oldest document second. */
export function proposedAllocations(
  db: DbState,
  customerId: number,
  amount: number,
): { allocations: ReceiptAllocationPreview[]; advance_amount: number } {
  const items = db.ar_open_items
    .filter((i) => i.customer_id === customerId && i.open_amount > 0)
    .slice()
    .sort(
      (a, b) =>
        a.due_date.localeCompare(b.due_date) || a.doc_date.localeCompare(b.doc_date) || a.id - b.id,
    );
  let remaining = amount;
  const allocations: ReceiptAllocationPreview[] = [];
  for (const item of items) {
    if (remaining <= 0) break;
    const proposed = Math.min(item.open_amount, remaining);
    remaining -= proposed;
    allocations.push({
      open_item_id: item.id,
      doc_no: item.doc_no,
      doc_date: item.doc_date,
      due_date: item.due_date,
      original_amount: item.original_amount,
      open_amount: item.open_amount,
      proposed,
    });
  }
  return { allocations, advance_amount: Math.max(0, remaining) };
}

/** Settings `ageing.buckets` = [30, 60, 90, 120]; anything older falls into the final bucket. */
export function ageingBuckets(boundaries: number[]): AgeingBucketDef[] {
  const out: AgeingBucketDef[] = [{ key: 'current', max_days: 0 }];
  let previous = 0;
  boundaries.forEach((max, i) => {
    out.push({ key: i === 0 ? 'd1_30' : `d${previous + 1}_${max}`, max_days: max });
    previous = max;
  });
  out.push({ key: 'd120_plus', max_days: null });
  return out;
}

function bucketKey(due: Ymd, asOf: Ymd, buckets: AgeingBucketDef[]): string {
  const overdue = daysBetween(due, asOf);
  if (overdue <= 0) return 'current';
  for (const b of buckets) {
    if (b.max_days === null) return b.key;
    if (b.max_days > 0 && overdue <= b.max_days) return b.key;
  }
  return buckets[buckets.length - 1]?.key ?? 'current';
}

export function computeAgeing(db: DbState, asOf: Ymd, boundaries: number[]): ArAgeingResult {
  const buckets = ageingBuckets(boundaries);
  const rows = new Map<number, ArAgeingRow>();
  for (const item of db.ar_open_items) {
    if (item.open_amount <= 0) continue;
    const customer = db.customers.find((c) => c.id === item.customer_id);
    if (!customer) continue;
    let row = rows.get(customer.id);
    if (!row) {
      row = {
        customer_id: customer.id,
        code: customer.code,
        name: customer.name,
        total: 0,
        buckets: Object.fromEntries(buckets.map((b) => [b.key, 0])),
      };
      rows.set(customer.id, row);
    }
    const key = bucketKey(item.due_date, asOf, buckets);
    row.buckets[key] = (row.buckets[key] ?? 0) + item.open_amount;
    row.total += item.open_amount;
  }
  const totals: Record<string, number> = Object.fromEntries(buckets.map((b) => [b.key, 0]));
  let grand_total = 0;
  for (const row of rows.values()) {
    grand_total += row.total;
    for (const b of buckets) totals[b.key] = (totals[b.key] ?? 0) + (row.buckets[b.key] ?? 0);
  }
  return {
    as_of: asOf,
    buckets,
    rows: [...rows.values()].sort((a, b) => b.total - a.total),
    totals,
    grand_total,
  };
}
