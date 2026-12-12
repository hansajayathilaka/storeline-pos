import { onHandMap } from '../db';
import type { DashboardTile } from '../../types';
import { requireSession, type HandlerTable } from './context';

/**
 * Slice 1: sales, receipts and draft figures are static seed numbers (no invoices exist yet).
 * Stock, receivable and payable figures are derived from the seeded masters.
 * Role selection follows PA-07; F18-FR-007 defines only the owner dashboard.
 */
export const dashboardHandlers: HandlerTable = {
  dashboard_get(ctx) {
    const user = requireSession(ctx);
    const db = ctx.db;
    const on = onHandMap(db);
    const stock = db.items.filter((i) => i.is_active && i.is_stock);
    const low = stock.filter((i) => (on.get(i.id) ?? 0) <= i.reorder_level).length;
    const negative = stock.filter((i) => (on.get(i.id) ?? 0) < 0).length;
    const receivables = db.customers.reduce((a, c) => a + c.balance, 0);
    const overdue = db.customers.reduce((a, c) => a + c.overdue, 0);
    const payables = db.suppliers.reduce((a, s) => a + s.balance, 0);
    const lastBackup = [...db.backups].sort((a, b) =>
      b.finished_at.localeCompare(a.finished_at),
    )[0];

    const T: Record<string, DashboardTile> = {
      sales_today: {
        key: 'sales_today',
        kind: 'money',
        value: 18_435_000,
        secondary: 2_755_000,
        tone: 'normal',
      },
      gross_profit: { key: 'gross_profit', kind: 'money', value: 3_870_500, tone: 'good' },
      receipts_today: { key: 'receipts_today', kind: 'money', value: 2_200_000 },
      cheques_due: { key: 'cheques_due', kind: 'count', value: 3, tone: 'warning' },
      low_stock: {
        key: 'low_stock',
        kind: 'count',
        value: low,
        tone: low > 0 ? 'warning' : 'normal',
      },
      negative_stock: {
        key: 'negative_stock',
        kind: 'count',
        value: negative,
        tone: negative > 0 ? 'danger' : 'normal',
      },
      overdue_receivables: {
        key: 'overdue_receivables',
        kind: 'money',
        value: overdue,
        tone: overdue > 0 ? 'danger' : 'normal',
      },
      payables_week: {
        key: 'payables_week',
        kind: 'money',
        value: Math.floor((payables * 4) / 10),
      },
      receivables_total: { key: 'receivables_total', kind: 'money', value: receivables },
      payables_total: { key: 'payables_total', kind: 'money', value: payables },
      parked_drafts: { key: 'parked_drafts', kind: 'count', value: 3 },
      grn_drafts: { key: 'grn_drafts', kind: 'count', value: 3 },
      last_backup: {
        key: 'last_backup',
        kind: 'datetime',
        value: lastBackup?.finished_at ?? '',
        tone: 'good',
      },
      integrity: { key: 'integrity', kind: 'text', value: 'OK', tone: 'good' },
    };

    const order: Record<string, string[]> = {
      OWNER: [
        'sales_today',
        'gross_profit',
        'receipts_today',
        'cheques_due',
        'low_stock',
        'negative_stock',
        'overdue_receivables',
        'payables_week',
        'last_backup',
        'integrity',
      ],
      MANAGER: [
        'sales_today',
        'gross_profit',
        'receipts_today',
        'cheques_due',
        'low_stock',
        'negative_stock',
        'overdue_receivables',
        'payables_week',
        'last_backup',
      ],
      CASHIER: ['sales_today', 'receipts_today', 'parked_drafts'],
      STOREKEEPER: ['low_stock', 'negative_stock', 'grn_drafts'],
      ACCOUNTANT: [
        'receivables_total',
        'overdue_receivables',
        'payables_total',
        'payables_week',
        'cheques_due',
        'receipts_today',
      ],
    };
    const keys = (order[user.role_code] ?? []).filter(
      (k) => k !== 'gross_profit' || ctx.permissions.includes('reports.profit'),
    );
    return {
      business_date: db.anchor_date,
      tiles: keys.map((k) => structuredClone(T[k] as DashboardTile)),
    };
  },
};
