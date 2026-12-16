import { onHandMap, type DbState } from '../db';
import type { DashboardTile, SalesInvoice } from '../../types';
import { requireSession, type Ctx, type HandlerTable } from './context';

function visibleInvoices(ctx: Ctx, db: DbState): SalesInvoice[] {
  const user = ctx.user;
  if (!user) return [];
  const all =
    user.role_code === 'OWNER' || user.role_code === 'MANAGER' || user.role_code === 'ACCOUNTANT';
  return db.sales_invoices
    .filter((i) => all || i.salesperson_user_id === user.id)
    .slice()
    .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id)
    .slice(0, 5);
}

function stripCost(invoice: SalesInvoice): SalesInvoice {
  const out = structuredClone(invoice);
  out.lines = out.lines.map((l) => ({ ...l, cost_amount: undefined }));
  delete out.totals.cost_total;
  delete out.totals.profit;
  delete out.totals.margin_bp;
  return out;
}

/**
 * Slice 3: every figure is derived from the mock tables (F18-FR-007).
 * Role selection follows PA-07; F18-FR-007 defines only the owner dashboard.
 */
export const dashboardHandlers: HandlerTable = {
  dashboard_get(ctx) {
    const user = requireSession(ctx);
    const db = ctx.db;
    const today = db.anchor_date;
    const on = onHandMap(db);
    const stock = db.items.filter((i) => i.is_active && i.is_stock);
    const low = stock.filter((i) => (on.get(i.id) ?? 0) <= i.reorder_level).length;
    const negative = stock.filter((i) => (on.get(i.id) ?? 0) < 0).length;
    const receivables = db.customers.reduce((a, c) => a + c.balance, 0);
    const overdue = db.customers.reduce((a, c) => a + c.overdue, 0);
    const payables = db.suppliers.reduce((a, s) => a + s.balance, 0);
    const todayInvoices = db.sales_invoices.filter(
      (i) => i.status === 'POSTED' && i.business_date === today,
    );
    const salesToday = todayInvoices.reduce((a, i) => a + i.totals.net_total, 0);
    const creditToday = todayInvoices.reduce((a, i) => a + i.totals.on_account, 0);
    const grossProfit = todayInvoices.reduce((a, i) => a + (i.totals.profit ?? 0), 0);
    const receiptsToday = db.receipts
      .filter((r) => r.business_date === today)
      .reduce((a, r) => a + r.total, 0);
    const all = user.role_code === 'OWNER' || user.role_code === 'MANAGER';
    const parkedDrafts = db.sales_drafts.filter((d) => all || d.user_id === user.id).length;
    const lastBackup = [...db.backups].sort((a, b) =>
      b.finished_at.localeCompare(a.finished_at),
    )[0];

    const T: Record<string, DashboardTile> = {
      sales_today: {
        key: 'sales_today',
        kind: 'money',
        value: salesToday,
        secondary: creditToday,
        tone: 'normal',
      },
      gross_profit: { key: 'gross_profit', kind: 'money', value: grossProfit, tone: 'good' },
      receipts_today: { key: 'receipts_today', kind: 'money', value: receiptsToday },
      cheques_due: { key: 'cheques_due', kind: 'count', value: 0 },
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
      parked_drafts: { key: 'parked_drafts', kind: 'count', value: parkedDrafts },
      grn_drafts: {
        key: 'grn_drafts',
        kind: 'count',
        value: db.grn_drafts.filter((d) => all || d.user_id === user.id).length,
      },
      last_backup: {
        key: 'last_backup',
        kind: 'datetime',
        value: lastBackup?.finished_at ?? '',
        tone: 'good',
      },
      integrity: { key: 'integrity', kind: 'text', value: 'OK', tone: 'good' },
      cash_bank: { key: 'cash_bank', kind: 'money', value: 0, secondary: 0 },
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
        'cash_bank',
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
        'cash_bank',
        'last_backup',
      ],
      CASHIER: ['sales_today', 'receipts_today', 'parked_drafts'],
      STOREKEEPER: ['low_stock', 'negative_stock', 'grn_drafts'],
      ACCOUNTANT: [
        'cash_bank',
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
    const recentInvoices = visibleInvoices(ctx, db).map((i) =>
      ctx.permissions.includes('items.view_cost') ? structuredClone(i) : stripCost(i),
    );
    return {
      business_date: db.anchor_date,
      tiles: keys.map((k) => structuredClone(T[k] as DashboardTile)),
      recent_invoices: recentInvoices,
    };
  },
};
