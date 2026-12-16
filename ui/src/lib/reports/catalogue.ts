import type { ReportGroup, ReportId } from '../api/types';

/**
 * F18 §4 catalogue. `available` reports are implemented in this prototype; the rest are shown
 * greyed out so testers can see the full catalogue. Permission filtering happens in the UI and,
 * for every run, again in the mock handler.
 */
export interface ReportDef {
  id: ReportId | string;
  titleKey: string;
  /** Plain title for the fixed-width print text (backend-side, not UI chrome). */
  printTitle: string;
  group: ReportGroup;
  permission: string[];
  available: boolean;
}

const def = (
  id: ReportId | string,
  group: ReportGroup,
  permission: string[],
  available = false,
): ReportDef => ({
  id,
  titleKey: `rep.name.${id}`,
  printTitle: id.replace(/_/g, ' ').replace(/\b\w/g, (c) => c.toUpperCase()),
  group,
  permission,
  available,
});

export const REPORT_GROUPS: ReportGroup[] = [
  'sales',
  'stock',
  'purchasing',
  'customers',
  'suppliers',
  'accounts',
  'system',
];

export const REPORTS: ReportDef[] = [
  // Sales (permissions as the backend checks them, F18-FR-004)
  def('daily_sales_summary', 'sales', ['reports.sales', 'reports.sales.own_day'], true),
  def('invoice_register', 'sales', ['reports.sales'], true),
  def('sales_by_item', 'sales', ['reports.sales'], true),
  def('sales_by_category', 'sales', ['reports.sales'], true),
  def('sales_by_make', 'sales', ['reports.sales'], true),
  def('sales_by_customer', 'sales', ['reports.sales'], true),
  def('sales_by_salesperson', 'sales', ['reports.sales'], true),
  def('gross_profit_by_invoice', 'sales', ['reports.profit'], true),
  def('sales_returns', 'sales', ['reports.sales'], true),
  def('quotations', 'sales', ['reports.sales'], true),
  def('insurance_bills', 'sales', ['reports.sales'], true),
  def('price_override_log', 'sales', ['reports.sales'], true),
  // Stock
  def('price_list', 'stock', ['reports.sales']),
  def('stock_balance', 'stock', ['reports.profit']),
  def('stock_valuation', 'stock', ['stock.view', 'reports.profit'], true),
  def('reorder', 'stock', ['reports.profit']),
  def('negative_stock', 'stock', ['reports.profit']),
  def('item_stock_ledger', 'stock', ['reports.profit']),
  // Purchasing (stock.view, F18 §4)
  def('grn_register', 'purchasing', ['stock.view'], true),
  def('purchases_by_supplier', 'purchasing', ['stock.view'], true),
  def('purchases_by_item', 'purchasing', ['stock.view'], true),
  def('purchases_by_category', 'purchasing', ['stock.view'], true),
  def('purchase_returns', 'purchasing', ['stock.view'], true),
  def('price_change', 'purchasing', ['stock.view'], true),
  // Customers
  def('customer_balances', 'customers', ['reports.sales']),
  def('open_invoices', 'customers', ['reports.sales']),
  def('customer_statement', 'customers', ['reports.sales']),
  def('receivables_ageing', 'customers', ['reports.sales'], true),
  def('receipts_register', 'customers', ['reports.sales']),
  // Suppliers
  def('supplier_balances', 'suppliers', ['reports.sales']),
  def('supplier_ageing', 'suppliers', ['reports.sales']),
  def('payments_register', 'suppliers', ['reports.sales']),
  // Accounts
  def('trial_balance', 'accounts', ['reports.profit']),
  def('profit_and_loss', 'accounts', ['reports.profit']),
  def('balance_sheet', 'accounts', ['reports.profit']),
  def('cash_book', 'accounts', ['reports.profit']),
  // System
  def('audit_log', 'system', ['audit.view']),
  def('backup_history', 'system', ['settings.*']),
  def('import_report', 'system', ['settings.*']),
];

export function findReport(id: string): ReportDef | undefined {
  return REPORTS.find((r) => r.id === id);
}
