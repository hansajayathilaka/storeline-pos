import type { ReportGroup, ReportId } from '../api/types';
import type { ShopModule } from '../shell/menu';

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
  'mechanics',
  'accounts',
  'system',
];

/** Stock reports read the item master and the stock ledger (F05): stock.view or reports.profit. */
const STOCK = ['stock.view', 'reports.profit'];
/** Customer ledger reports (F10). */
const CUSTOMERS = ['receivables.receipt', 'receivables.adjust'];
/** Cheque registers (F11): the cheque book, or the receipt / payment rights that hold cheques. */
const CHEQUES = ['cheques.manage', 'receivables.receipt', 'payables.payment'];
/** Supplier ledger reports (F12). */
const SUPPLIERS = ['payables.payment', 'payables.adjust'];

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
  def('price_list', 'stock', STOCK, true),
  def('stock_balance', 'stock', STOCK, true),
  def('stock_valuation', 'stock', STOCK, true),
  def('reorder', 'stock', STOCK, true),
  def('sales_velocity', 'stock', STOCK, true),
  def('item_stock_ledger', 'stock', STOCK, true),
  def('negative_stock', 'stock', STOCK, true),
  def('slow_moving_stock', 'stock', STOCK, true),
  def('stock_count_variance', 'stock', STOCK, true),
  def('stock_adjustments_register', 'stock', STOCK, true),
  // Purchasing (stock.view, F13)
  def('grn_register', 'purchasing', ['stock.view'], true),
  def('purchases_by_supplier', 'purchasing', ['stock.view'], true),
  def('purchases_by_item', 'purchasing', ['stock.view'], true),
  def('purchases_by_category', 'purchasing', ['stock.view'], true),
  def('purchase_returns', 'purchasing', ['stock.view'], true),
  def('price_change', 'purchasing', ['stock.view'], true),
  // Customers (F10, F11)
  def('customer_list', 'customers', CUSTOMERS, true),
  def('customer_balances', 'customers', CUSTOMERS, true),
  def('open_invoices', 'customers', CUSTOMERS, true),
  def('customer_statement', 'customers', CUSTOMERS, true),
  def('receivables_ageing', 'customers', CUSTOMERS, true),
  def('receipts_register', 'customers', CUSTOMERS, true),
  def('overdue_follow_up', 'customers', CUSTOMERS, true),
  def('postdated_cheques_register', 'customers', CHEQUES, true),
  def('deposited_returned_cheques', 'customers', CHEQUES, true),
  // Suppliers (F12, F11 issued cheques)
  def('supplier_balances', 'suppliers', SUPPLIERS, true),
  def('supplier_overdue', 'suppliers', SUPPLIERS, true),
  def('supplier_outstanding_invoices', 'suppliers', SUPPLIERS, true),
  def('supplier_ageing', 'suppliers', SUPPLIERS, true),
  def('supplier_statement', 'suppliers', SUPPLIERS, true),
  def('payments_register', 'suppliers', SUPPLIERS, true),
  def('payment_proposal', 'suppliers', SUPPLIERS, true),
  def('issued_cheques', 'suppliers', CHEQUES, true),
  // Mechanics (F15)
  def('commission_statement', 'mechanics', ['reports.sales'], true),
  def('commission_summary', 'mechanics', ['reports.sales'], true),
  def('sales_by_mechanic', 'mechanics', ['reports.sales'], true),
  // Accounts (F16 GL, F17 tax): trial balance, statements and books need gl.view; P&L and balance
  // sheet need reports.profit (F18-FR-004).
  def('trial_balance', 'accounts', ['gl.view'], true),
  def('profit_and_loss', 'accounts', ['reports.profit'], true),
  def('balance_sheet', 'accounts', ['reports.profit'], true),
  def('account_ledger', 'accounts', ['gl.view'], true),
  def('day_book', 'accounts', ['gl.view'], true),
  def('voucher_register', 'accounts', ['gl.view'], true),
  def('cash_book', 'accounts', ['gl.view'], true),
  def('bank_book', 'accounts', ['gl.view'], true),
  def('bank_reconciliation_report', 'accounts', ['gl.view'], true),
  def('monthly_comparison', 'accounts', ['gl.view'], true),
  def('tax_output', 'accounts', ['gl.view'], true),
  def('tax_input', 'accounts', ['gl.view'], true),
  def('tax_summary', 'accounts', ['gl.view'], true),
  def('turnover_levy', 'accounts', ['gl.view'], true),
  // System: audit (audit.view), backups (backup.run), import and integrity (settings.view)
  def('audit_log', 'system', ['audit.view'], true),
  def('backup_history', 'system', ['backup.run'], true),
  def('import_report', 'system', ['settings.view'], true),
  def('integrity_check_report', 'system', ['settings.view'], true),
];

/** The shop module a report belongs to: hidden from the list while that module is off. */
export function reportModule(def: ReportDef): ShopModule | undefined {
  if (def.group === 'mechanics') return 'mechanics';
  return def.id === 'insurance_bills' ? 'insurance' : undefined;
}

export function findReport(id: string): ReportDef | undefined {
  return REPORTS.find((r) => r.id === id);
}
