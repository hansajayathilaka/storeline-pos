/** Navigation map (plan §3). Pure data: labels are i18n keys, permissions are matched by the session. */

/** The parts of Storeline a shop can switch off (settings `modules.*`). */
export type ShopModule = 'vehicles' | 'mechanics' | 'insurance';

export interface MenuEntry {
  screen: string;
  titleKey: string;
  /** Show only if the session holds at least one of these. */
  permission?: string[];
  /** Hidden while the shop has this module switched off. */
  module?: ShopModule;
  /** Key shown next to the entry (display only; the binding lives with the screen or the shell). */
  shortcut?: string;
  /** Prototype slice that delivers the screen (plan §10); used by the "coming later" panel. */
  slice: number;
  phase: 'P0' | 'P1';
  keywords?: string[];
}

export interface MenuModule {
  id: string;
  labelKey: string;
  /** Alt+<altKey> opens the module (PA-01). */
  altKey: string;
  permission?: string[];
  /** Visible but greyed out (Accounts). */
  disabled?: boolean;
  entries: MenuEntry[];
}

export const MODULES: MenuModule[] = [
  {
    id: 'sales',
    labelKey: 'module.sales',
    altKey: 's',
    entries: [
      {
        screen: 'sales.invoice.new',
        titleKey: 'menu.sales.newInvoice',
        permission: ['sales.invoice.create'],
        shortcut: 'F2',
        slice: 2,
        phase: 'P0',
        keywords: ['sale', 'bill', 'counter', 'pos'],
      },
      {
        screen: 'sales.drafts',
        titleKey: 'menu.sales.drafts',
        permission: ['sales.invoice.create'],
        slice: 2,
        phase: 'P0',
        keywords: ['parked', 'held'],
      },
      {
        screen: 'sales.invoices',
        titleKey: 'menu.sales.invoices',
        permission: ['sales.invoice.create', 'sales.reprint', 'reports.sales'],
        slice: 3,
        phase: 'P0',
        keywords: ['search', 'reprint', 'void'],
      },
      {
        screen: 'sales.daily_summary',
        titleKey: 'menu.sales.dailySummary',
        permission: ['reports.sales', 'reports.sales.own_day'],
        slice: 3,
        phase: 'P0',
        keywords: ['day end', 'takings'],
      },
      {
        screen: 'sales.cash_up',
        titleKey: 'menu.sales.cashUp',
        permission: ['sales.invoice.create'],
        slice: 3,
        phase: 'P0',
        keywords: ['day end', 'denominations', 'till'],
      },
      {
        screen: 'sales.quotations',
        titleKey: 'menu.sales.quotations',
        permission: ['sales.quotation.*'],
        slice: 6,
        phase: 'P1',
        keywords: ['estimate', 'quote'],
      },
      {
        screen: 'sales.returns',
        titleKey: 'menu.sales.returns',
        permission: ['sales.return.create'],
        slice: 6,
        phase: 'P1',
        keywords: ['refund'],
      },
      {
        screen: 'sales.insurance',
        titleKey: 'menu.sales.insurance',
        permission: ['sales.insurance_bill.*'],
        module: 'insurance',
        slice: 6,
        phase: 'P1',
        keywords: ['claim', 'insurer', 'insurance bill'],
      },
    ],
  },
  {
    id: 'stock',
    labelKey: 'module.stock',
    altKey: 'k',
    entries: [
      {
        screen: 'stock.inventory',
        titleKey: 'menu.stock.inventory',
        slice: 4,
        phase: 'P0',
        keywords: ['on hand', 'reorder', 'low stock'],
      },
      {
        screen: 'stock.history',
        titleKey: 'menu.stock.history',
        slice: 4,
        phase: 'P0',
        keywords: ['movements', 'ledger'],
      },
      {
        screen: 'stock.counts',
        titleKey: 'menu.stock.counts',
        permission: ['stock.count', 'stock.view'],
        slice: 8,
        phase: 'P0',
        keywords: ['stock take', 'physical count', 'variance', 'inventory count'],
      },
      {
        screen: 'stock.opening',
        titleKey: 'menu.stock.opening',
        permission: ['stock.count'],
        slice: 8,
        phase: 'P0',
        keywords: ['go-live', 'opening balance', 'opening stock'],
      },
      {
        screen: 'stock.adjustments',
        titleKey: 'menu.stock.adjustments',
        permission: ['stock.adjust', 'stock.view'],
        slice: 8,
        phase: 'P0',
        keywords: ['damaged', 'lost', 'found', 'write off', 'correction'],
      },
      {
        screen: 'labels.print',
        titleKey: 'menu.stock.labels',
        permission: ['labels.print'],
        slice: 6,
        phase: 'P1',
        keywords: ['price tags', 'barcode'],
      },
    ],
  },
  {
    id: 'purchasing',
    labelKey: 'module.purchasing',
    altKey: 'p',
    permission: ['stock.receive'],
    entries: [
      {
        screen: 'grn.list',
        titleKey: 'menu.purchasing.grns',
        permission: ['stock.receive'],
        slice: 4,
        phase: 'P0',
        keywords: ['goods received', 'purchases'],
      },
      {
        screen: 'grn.new',
        titleKey: 'menu.purchasing.newGrn',
        permission: ['stock.receive'],
        slice: 4,
        phase: 'P0',
        keywords: ['receive goods', 'purchase'],
      },
    ],
  },
  {
    id: 'master',
    labelKey: 'module.master',
    altKey: 'm',
    entries: [
      {
        screen: 'items.list',
        titleKey: 'menu.stock.items',
        slice: 4,
        phase: 'P0',
        keywords: ['catalogue', 'parts', 'products'],
      },
      {
        screen: 'refdata.categories',
        titleKey: 'menu.stock.categories',
        permission: ['items.edit'],
        slice: 4,
        phase: 'P0',
        keywords: ['group'],
      },
      {
        screen: 'refdata.makes',
        titleKey: 'menu.stock.makes',
        permission: ['items.edit'],
        slice: 4,
        phase: 'P0',
        keywords: ['brand', 'manufacturer'],
      },
      {
        screen: 'refdata.vehicles',
        titleKey: 'menu.stock.vehicles',
        permission: ['items.edit'],
        module: 'vehicles',
        slice: 4,
        phase: 'P0',
        keywords: ['vehicle model', 'fitment'],
      },
      {
        screen: 'refdata.lists',
        titleKey: 'menu.stock.lists',
        permission: ['items.edit'],
        slice: 4,
        phase: 'P0',
        keywords: ['country', 'unit of measure', 'bank'],
      },
      {
        screen: 'customers.list',
        titleKey: 'menu.customers.list',
        slice: 3,
        phase: 'P0',
        keywords: ['receivables', 'garage'],
      },
      {
        screen: 'suppliers.list',
        titleKey: 'menu.suppliers.list',
        permission: ['suppliers.edit', 'stock.receive'],
        slice: 4,
        phase: 'P0',
        keywords: ['payables', 'vendors'],
      },
      {
        screen: 'mechanics.list',
        titleKey: 'menu.mechanics.list',
        permission: ['mechanics.manage'],
        module: 'mechanics',
        slice: 6,
        phase: 'P1',
        keywords: ['commission'],
      },
    ],
  },
  {
    id: 'accounts',
    labelKey: 'module.accounts',
    altKey: 'a',
    permission: [
      'gl.view',
      'gl.bank.reconcile',
      'gl.accounts.manage',
      'gl.voucher',
      'gl.journal',
      'payables.payment',
      'receivables.adjust',
      'cheques.manage',
    ],
    entries: [
      {
        screen: 'accounts.bank_cash',
        titleKey: 'menu.accounts.bankCash',
        permission: ['gl.view', 'gl.bank.reconcile', 'gl.accounts.manage'],
        slice: 9,
        phase: 'P1',
        keywords: ['bank', 'cash', 'account'],
      },
      {
        screen: 'accounts.chart',
        titleKey: 'ledger.chart.title',
        permission: ['gl.view', 'gl.accounts.manage'],
        slice: 6,
        phase: 'P1',
        keywords: ['general ledger', 'chart of accounts', 'expense'],
      },
      {
        screen: 'accounts.books',
        titleKey: 'menu.accounts.books',
        permission: ['gl.view', 'gl.bank.reconcile'],
        slice: 9,
        phase: 'P1',
        keywords: ['cash book', 'bank book', 'ledger'],
      },
      {
        screen: 'accounts.bank_rec',
        titleKey: 'menu.accounts.bankRec',
        permission: ['gl.bank.reconcile'],
        slice: 9,
        phase: 'P1',
        keywords: ['reconcile', 'statement'],
      },
      {
        screen: 'accounts.periods',
        titleKey: 'menu.accounts.periods',
        permission: ['gl.view', 'gl.period.close', 'gl.period.reopen', 'gl.year.close'],
        slice: 17,
        phase: 'P1',
        keywords: ['period', 'close', 'year end', 'year-end', 'fiscal', 'lock'],
      },
      {
        screen: 'accounts.recurring',
        titleKey: 'menu.accounts.recurring',
        permission: ['gl.view', 'gl.voucher', 'gl.accounts.manage'],
        slice: 18,
        phase: 'P1',
        keywords: ['recurring', 'rent', 'salary', 'monthly', 'template'],
      },
      {
        screen: 'accounts.payment',
        titleKey: 'menu.accounts.payment',
        permission: ['gl.voucher'],
        slice: 16,
        phase: 'P1',
        keywords: ['payment', 'pv', 'pay', 'cheque', 'expense', 'voucher'],
      },
      {
        screen: 'accounts.receipt',
        titleKey: 'menu.accounts.receipt',
        permission: ['gl.voucher'],
        slice: 16,
        phase: 'P1',
        keywords: ['receipt', 'rv', 'received', 'capital', 'income', 'voucher'],
      },
      {
        screen: 'accounts.transfer',
        titleKey: 'menu.accounts.transfer',
        permission: ['gl.voucher'],
        slice: 16,
        phase: 'P1',
        keywords: ['transfer', 'deposit', 'withdrawal', 'cash to bank', 'bank to cash'],
      },
      {
        screen: 'accounts.journal',
        titleKey: 'menu.accounts.journal',
        permission: ['gl.journal'],
        slice: 16,
        phase: 'P1',
        keywords: ['journal', 'jv', 'general journal', 'adjustment'],
      },
      {
        screen: 'cheques.register',
        titleKey: 'menu.customers.cheques',
        permission: ['cheques.manage'],
        slice: 6,
        phase: 'P1',
        keywords: ['pdc', 'post-dated'],
      },
    ],
  },
  {
    id: 'reports',
    labelKey: 'module.reports',
    altKey: 'r',
    permission: ['reports.sales', 'reports.sales.own_day', 'reports.profit', 'gl.view'],
    entries: [
      {
        screen: 'reports.index',
        titleKey: 'menu.reports.index',
        permission: ['reports.sales', 'reports.sales.own_day', 'reports.profit'],
        slice: 5,
        phase: 'P0',
        keywords: ['valuation', 'ageing', 'register'],
      },
      {
        screen: 'reports.tax',
        titleKey: 'menu.reports.tax',
        permission: ['gl.view'],
        slice: 17,
        phase: 'P1',
        keywords: ['tax', 'output', 'input', 'vat', 'levy', 'summary'],
      },
    ],
  },
  {
    id: 'settings',
    labelKey: 'module.settings',
    altKey: 't',
    permission: ['settings.*', 'users.*', 'roles.*', 'audit.view'],
    entries: [
      {
        screen: 'settings.company',
        titleKey: 'menu.settings.company',
        permission: ['settings.*'],
        slice: 5,
        phase: 'P0',
        keywords: ['shop', 'profile'],
      },
      {
        screen: 'settings.catalogue',
        titleKey: 'menu.settings.catalogue',
        permission: ['settings.*'],
        slice: 5,
        phase: 'P0',
        keywords: ['options', 'configuration'],
      },
      {
        screen: 'settings.number_series',
        titleKey: 'menu.settings.numberSeries',
        permission: ['settings.*'],
        slice: 5,
        phase: 'P0',
        keywords: ['numbering', 'prefix'],
      },
      {
        screen: 'settings.tax',
        titleKey: 'menu.settings.tax',
        permission: ['settings.*'],
        slice: 17,
        phase: 'P1',
        keywords: ['tax', 'vat', 'enable', 'registration', 'settlement'],
      },
      {
        screen: 'settings.taxCodes',
        titleKey: 'menu.settings.taxCodes',
        permission: ['settings.*'],
        slice: 17,
        phase: 'P1',
        keywords: ['tax code', 'vat rate', 'rate', 'levy', 'exempt', 'zero'],
      },
      {
        screen: 'users.list',
        titleKey: 'menu.settings.users',
        permission: ['users.*'],
        slice: 5,
        phase: 'P0',
        keywords: ['staff', 'pin'],
      },
      {
        screen: 'roles.matrix',
        titleKey: 'menu.settings.roles',
        permission: ['roles.*'],
        slice: 5,
        phase: 'P0',
        keywords: ['permissions'],
      },
      {
        screen: 'settings.backup',
        titleKey: 'menu.settings.backup',
        permission: ['settings.*'],
        slice: 6,
        phase: 'P1',
        keywords: ['restore'],
      },
      {
        screen: 'settings.masters_import',
        titleKey: 'menu.settings.masters_import',
        permission: ['masters.import'],
        slice: 6,
        phase: 'P1',
        keywords: ['legacy', 'migrate', 'items', 'customers', 'suppliers', 'master data'],
      },
      {
        screen: 'settings.printers',
        titleKey: 'menu.settings.printers',
        permission: ['settings.*'],
        slice: 6,
        phase: 'P1',
        keywords: ['templates'],
      },
      {
        screen: 'audit.log',
        titleKey: 'menu.settings.audit',
        permission: ['audit.view'],
        slice: 6,
        phase: 'P1',
        keywords: ['history'],
      },
    ],
  },
];

/** Dashboard is the pinned home tab and not part of any module. */
export const DASHBOARD_SCREEN = 'dashboard';

export function findEntry(screen: string): MenuEntry | undefined {
  for (const m of MODULES) {
    const e = m.entries.find((x) => x.screen === screen);
    if (e) return e;
  }
  return undefined;
}

/** Screens opened from a row or a search result rather than from the menu. */
const EXTRA: Record<string, { titleKey: string; slice: number; multiInstance: boolean }> = {
  'sales.invoice.view': { titleKey: 'screen.invoiceView', slice: 3, multiInstance: true },
  'items.card': { titleKey: 'screen.itemCard', slice: 4, multiInstance: true },
  'customers.card': { titleKey: 'screen.customerCard', slice: 3, multiInstance: true },
  'suppliers.card': { titleKey: 'screen.supplierCard', slice: 4, multiInstance: true },
};

export interface ScreenInfo {
  titleKey: string;
  slice: number;
  multiInstance: boolean;
}

/** Title, delivering slice and instancing of a screen that is not registered yet. */
export function describeScreen(screen: string): ScreenInfo {
  const entry = findEntry(screen);
  if (entry)
    return {
      titleKey: entry.titleKey,
      slice: entry.slice,
      multiInstance: screen === 'sales.invoice.new' || screen === 'grn.new',
    };
  return EXTRA[screen] ?? { titleKey: 'screen.unknown', slice: 0, multiInstance: false };
}
