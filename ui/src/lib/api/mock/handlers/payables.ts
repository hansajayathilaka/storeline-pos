import type { ApEntry, SupplierCard } from '../../types';
import { apLedgerFor, openApItemsFor } from '../rules/ap';
import { fail, requirePermission, type HandlerTable } from './context';

const SUPPLIER_PERMS = ['suppliers.edit', 'stock.receive', 'payables.payment'];

export const payablesHandlers: HandlerTable = {
  suppliers_get(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    const supplier = ctx.db.suppliers.find((s) => s.id === req.id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    return structuredClone(supplier);
  },

  suppliers_card(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    const supplier = ctx.db.suppliers.find((s) => s.id === req.id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    const today = ctx.db.anchor_date;
    const open_items = openApItemsFor(ctx.db, supplier.id, today, false);
    const ledger = apLedgerFor(ctx.db, supplier.id);
    const open_total = open_items.reduce((a, i) => a + i.open_amount, 0);
    const overdue_total = open_items
      .filter((i) => i.open_amount > 0 && i.due_date < today)
      .reduce((a, i) => a + i.open_amount, 0);
    const grns = ctx.db.grns
      .filter((g) => g.supplier_id === supplier.id)
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastGrn = grns[0];
    const supplied = new Map<number, { item_id: number; code: string; description: string }>();
    for (const g of grns) {
      for (const l of g.lines) {
        if (!supplied.has(l.item_id))
          supplied.set(l.item_id, {
            item_id: l.item_id,
            code: l.item_code,
            description: l.description,
          });
      }
    }
    const card: SupplierCard = {
      supplier: structuredClone(supplier),
      open_total,
      overdue_total,
      open_items,
      ledger,
      last_grn: lastGrn
        ? {
            id: lastGrn.id,
            number: lastGrn.number,
            business_date: lastGrn.business_date,
            grand_total: lastGrn.totals.grand_total,
          }
        : null,
      last_payment: null,
      items_supplied: [...supplied.values()].sort((a, b) => a.code.localeCompare(b.code)),
    };
    return structuredClone(card);
  },

  ap_ledger(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    if (!ctx.db.suppliers.some((s) => s.id === req.supplier_id))
      fail('NOT_FOUND', 'That supplier no longer exists.');
    const rows: ApEntry[] = apLedgerFor(ctx.db, req.supplier_id, req.from, req.to);
    return structuredClone(rows);
  },
};
