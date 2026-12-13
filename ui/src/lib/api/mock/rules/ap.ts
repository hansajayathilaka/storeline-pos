import type { ApEntry, ApOpenItem, Ymd } from '../../types';
import { daysBetween } from '../../../format/date';
import type { DbState } from '../db';

export function apStatusOf(original: number, open: number): ApOpenItem['status'] {
  if (original < 0) return open < 0 ? 'OPEN' : 'SETTLED';
  if (open <= 0) return 'SETTLED';
  return open < original ? 'PARTLY_PAID' : 'OPEN';
}

export function nextId(rows: { id: number }[]): number {
  return Math.max(0, ...rows.map((r) => r.id)) + 1;
}

/** Supplier balance = Σ open items (F12-BR-001 / F12-FR-011). */
export function syncSupplier(db: DbState, supplierId: number, today: Ymd): void {
  const supplier = db.suppliers.find((s) => s.id === supplierId);
  if (!supplier) return;
  const items = db.ap_open_items.filter((i) => i.supplier_id === supplierId && i.open_amount !== 0);
  supplier.balance = items.reduce((a, i) => a + i.open_amount, 0);
  void today;
}

export function openApItemsFor(
  db: DbState,
  supplierId: number,
  today: Ymd,
  includeSettled = false,
): ApOpenItem[] {
  return db.ap_open_items
    .filter((i) => i.supplier_id === supplierId && (includeSettled || i.open_amount !== 0))
    .map((i) => ({
      ...i,
      status: apStatusOf(i.original_amount, i.open_amount),
      overdue_days: i.open_amount > 0 ? Math.max(0, daysBetween(i.due_date, today)) : 0,
    }))
    .sort((a, b) => a.due_date.localeCompare(b.due_date) || a.id - b.id);
}

/** Payables ledger: a credit raises what we owe, a debit lowers it. Closing = supplier balance. */
export function apLedgerFor(db: DbState, supplierId: number, from?: Ymd, to?: Ymd): ApEntry[] {
  const rows = db.ap_entries
    .filter(
      (e) =>
        e.supplier_id === supplierId &&
        (from === undefined || e.business_date >= from) &&
        (to === undefined || e.business_date <= to),
    )
    .slice()
    .sort((a, b) => a.business_date.localeCompare(b.business_date) || a.id - b.id);
  let balance = 0;
  return rows.map((e) => {
    balance += e.credit - e.debit;
    return { ...e, running_balance: balance };
  });
}
