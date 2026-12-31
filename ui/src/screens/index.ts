import { api } from '../lib/api/client';
import type { GrnDraft, InvoiceDraft } from '../lib/api/types';
import { registerScreens } from '../lib/shell/registry';
import type { Tab } from '../lib/shell/tabs.svelte';

async function parkInvoice(tab: Tab): Promise<void> {
  const draft = tab.state.draft as InvoiceDraft | undefined;
  if (!draft) return;
  await api.sales.saveDraft({ draft });
}

async function parkGrn(tab: Tab): Promise<void> {
  const draft = tab.state.draft as GrnDraft | undefined;
  if (!draft) return;
  await api.grn.saveDraft({ draft });
}

/**
 * The screen registry. A later slice adds its screens here (one `load` per screen);
 * the shell, menu and palette need no change. Menu entries without a registered screen
 * open the "coming in a later prototype slice" panel.
 */
registerScreens([
  {
    id: 'dashboard',
    titleKey: 'screen.dashboard',
    closable: false,
    load: () => import('./f18-reports/DashboardScreen.svelte'),
  },
  {
    id: 'reports.index',
    titleKey: 'menu.reports.index',
    load: () => import('./f18-reports/ReportsIndexScreen.svelte'),
  },
  {
    id: 'reports.view',
    titleKey: 'screen.reportViewer',
    multiInstance: true,
    load: () => import('./f18-reports/ReportViewerScreen.svelte'),
  },
  {
    id: 'accounts.bank_cash',
    titleKey: 'ledger.accounts.title',
    load: () => import('./f16-ledger/AccountsScreen.svelte'),
  },
  {
    id: 'accounts.chart',
    titleKey: 'ledger.chart.title',
    load: () => import('./f16-ledger/ChartScreen.svelte'),
  },
  {
    id: 'accounts.books',
    titleKey: 'ledger.books.title',
    load: () => import('./f16-ledger/BooksScreen.svelte'),
  },
  {
    id: 'accounts.bank_rec',
    titleKey: 'ledger.rec.title',
    load: () => import('./f16-ledger/BankRecScreen.svelte'),
  },
  {
    id: 'accounts.periods',
    titleKey: 'ledger.periods.title',
    load: () => import('./f16-ledger/PeriodsScreen.svelte'),
  },
  {
    id: 'accounts.recurring',
    titleKey: 'recurring.title',
    load: () => import('./f16-ledger/RecurringScreen.svelte'),
  },
  {
    id: 'accounts.payment',
    titleKey: 'voucher.payment.title',
    load: () => import('./f16-ledger/PaymentScreen.svelte'),
  },
  {
    id: 'accounts.receipt',
    titleKey: 'voucher.receipt.title',
    load: () => import('./f16-ledger/ReceiptScreen.svelte'),
  },
  {
    id: 'accounts.transfer',
    titleKey: 'voucher.transfer.title',
    load: () => import('./f16-ledger/TransferScreen.svelte'),
  },
  {
    id: 'accounts.journal',
    titleKey: 'journal.title',
    load: () => import('./f16-ledger/JournalScreen.svelte'),
  },
  {
    id: 'settings.tax',
    titleKey: 'tax.settings.title',
    load: () => import('./f17-tax/TaxSettingsScreen.svelte'),
  },
  {
    id: 'settings.taxCodes',
    titleKey: 'tax.codes.title',
    load: () => import('./f17-tax/TaxCodesScreen.svelte'),
  },
  {
    id: 'reports.tax',
    titleKey: 'tax.reports.title',
    load: () => import('./f17-tax/TaxReportsScreen.svelte'),
  },
  {
    id: 'sales.invoice.new',
    titleKey: 'screen.invoice',
    multiInstance: true,
    document: true,
    counter: true,
    park: parkInvoice,
    load: () => import('./f06-sales/InvoiceScreen.svelte'),
  },
  {
    id: 'sales.drafts',
    titleKey: 'screen.drafts',
    park: undefined,
    load: () => import('./f06-sales/DraftsScreen.svelte'),
  },
  {
    id: 'sales.invoices',
    titleKey: 'screen.invoices',
    load: () => import('./f06-sales/InvoiceListScreen.svelte'),
  },
  {
    id: 'sales.invoice.view',
    titleKey: 'screen.invoiceView',
    multiInstance: true,
    document: true,
    load: () => import('./f06-sales/InvoiceViewScreen.svelte'),
  },
  {
    id: 'sales.daily_summary',
    titleKey: 'screen.dailySummary',
    load: () => import('./f06-sales/DailySummaryScreen.svelte'),
  },
  {
    id: 'sales.cash_up',
    titleKey: 'screen.cashUp',
    load: () => import('./f06-sales/CashUpScreen.svelte'),
  },
  {
    id: 'customers.list',
    titleKey: 'screen.customers',
    load: () => import('./f10-customers/CustomerListScreen.svelte'),
  },
  {
    id: 'customers.card',
    titleKey: 'screen.customerCard',
    multiInstance: true,
    document: true,
    load: () => import('./f10-customers/CustomerCardScreen.svelte'),
  },
  {
    id: 'items.list',
    titleKey: 'screen.items',
    load: () => import('./f04-items/ItemListScreen.svelte'),
  },
  {
    id: 'refdata.makes',
    titleKey: 'screen.makes',
    load: () => import('./f03-refdata/RefListScreen.svelte'),
  },
  {
    id: 'refdata.categories',
    titleKey: 'screen.categories',
    load: () => import('./f03-refdata/RefListScreen.svelte'),
  },
  {
    id: 'refdata.vehicles',
    titleKey: 'screen.vehicles',
    load: () => import('./f03-refdata/VehiclesScreen.svelte'),
  },
  {
    id: 'refdata.lists',
    titleKey: 'screen.lists',
    load: () => import('./f03-refdata/RefListScreen.svelte'),
  },
  {
    id: 'items.card',
    titleKey: 'screen.itemCard',
    multiInstance: true,
    document: true,
    load: () => import('./f04-items/ItemCardScreen.svelte'),
  },
  {
    id: 'stock.inventory',
    titleKey: 'screen.inventory',
    load: () => import('./f05-stock/InventoryScreen.svelte'),
  },
  {
    id: 'stock.history',
    titleKey: 'screen.stockHistory',
    multiInstance: true,
    document: true,
    load: () => import('./f05-stock/StockHistoryScreen.svelte'),
  },
  {
    id: 'stock.counts',
    titleKey: 'screen.stockCounts',
    multiInstance: true,
    document: true,
    load: () => import('./f05-stock/StockCountScreen.svelte'),
  },
  {
    id: 'stock.opening',
    titleKey: 'screen.stockOpening',
    multiInstance: true,
    document: true,
    load: () => import('./f05-stock/StockCountScreen.svelte'),
  },
  {
    id: 'stock.adjustments',
    titleKey: 'screen.stockAdjustments',
    multiInstance: true,
    document: true,
    load: () => import('./f05-stock/AdjustmentScreen.svelte'),
  },
  {
    id: 'sales.insurance',
    titleKey: 'screen.insurance',
    multiInstance: true,
    document: true,
    load: () => import('./f09-insurance/InsuranceBillScreen.svelte'),
  },
  {
    id: 'suppliers.list',
    titleKey: 'screen.suppliers',
    load: () => import('./f12-suppliers/SupplierListScreen.svelte'),
  },
  {
    id: 'suppliers.card',
    titleKey: 'screen.supplierCard',
    multiInstance: true,
    document: true,
    load: () => import('./f12-suppliers/SupplierCardScreen.svelte'),
  },
  {
    id: 'grn.list',
    titleKey: 'screen.grns',
    load: () => import('./f13-purchasing/GrnListScreen.svelte'),
  },
  {
    id: 'grn.new',
    titleKey: 'screen.grn',
    multiInstance: true,
    document: true,
    park: parkGrn,
    load: () => import('./f13-purchasing/GrnScreen.svelte'),
  },
  {
    id: 'settings.company',
    titleKey: 'menu.settings.company',
    load: () => import('./f02-settings/CompanyScreen.svelte'),
  },
  {
    id: 'settings.catalogue',
    titleKey: 'menu.settings.catalogue',
    load: () => import('./f02-settings/SettingsCatalogueScreen.svelte'),
  },
  {
    id: 'settings.number_series',
    titleKey: 'menu.settings.numberSeries',
    load: () => import('./f02-settings/NumberSeriesScreen.svelte'),
  },
  {
    id: 'users.list',
    titleKey: 'menu.settings.users',
    load: () => import('./f01-auth/UsersScreen.svelte'),
  },
  {
    id: 'roles.matrix',
    titleKey: 'menu.settings.roles',
    load: () => import('./f01-auth/RolesScreen.svelte'),
  },
  {
    id: 'sales.quotations',
    titleKey: 'menu.sales.quotations',
    load: () => import('./f08-quotations/QuotationsScreen.svelte'),
  },
  {
    id: 'sales.returns',
    titleKey: 'menu.sales.returns',
    load: () => import('./f07-returns/ReturnsScreen.svelte'),
  },
  {
    id: 'cheques.register',
    titleKey: 'menu.customers.cheques',
    load: () => import('./f11-cheques/ChequesScreen.svelte'),
  },
  {
    id: 'mechanics.list',
    titleKey: 'menu.mechanics.list',
    load: () => import('./f15-mechanics/MechanicsScreen.svelte'),
  },
  {
    id: 'audit.log',
    titleKey: 'menu.settings.audit',
    load: () => import('./f21-audit/AuditScreen.svelte'),
  },
  {
    id: 'settings.backup',
    titleKey: 'menu.settings.backup',
    load: () => import('./f20-backup/BackupScreen.svelte'),
  },
  {
    id: 'settings.masters_import',
    titleKey: 'menu.settings.masters_import',
    load: () => import('./f22-masters-import/MastersImportScreen.svelte'),
  },
  {
    id: 'labels.print',
    titleKey: 'menu.stock.labels',
    load: () => import('./f14-labels/LabelsScreen.svelte'),
  },
  {
    id: 'settings.printers',
    titleKey: 'menu.settings.printers',
    load: () => import('./f19-printers/PrintersScreen.svelte'),
  },
]);
