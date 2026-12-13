import { api } from '../lib/api/client';
import type { InvoiceDraft } from '../lib/api/types';
import { registerScreens } from '../lib/shell/registry';
import type { Tab } from '../lib/shell/tabs.svelte';

async function parkInvoice(tab: Tab): Promise<void> {
  const draft = tab.state.draft as InvoiceDraft | undefined;
  if (!draft) return;
  await api.sales.saveDraft({ draft });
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
]);
