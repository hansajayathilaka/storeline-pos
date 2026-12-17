import type { ReportId } from '../api/types';
import type { Ymd } from '../api/contract/common';

/**
 * The filter panel of each report (F18-FR-001), as data: the viewer draws the fields in
 * order. A field names the filter it sets; the choices and the option lists come from the
 * report result (`options`) or from the constants here. Every visible word is an i18n key.
 */
export type FilterKey =
  | 'from'
  | 'to'
  | 'account_id'
  | 'compare_from'
  | 'compare_to'
  | 'statement_balance'
  | 'user_code'
  | 'action'
  | 'entity'
  | 'date'
  | 'as_of'
  | 'user_id'
  | 'salesperson_user_id'
  | 'make_id'
  | 'vehicle_model_id'
  | 'supplier_id'
  | 'customer_id'
  | 'mechanic_id'
  | 'item_id'
  | 'count_id'
  | 'category'
  | 'status'
  | 'reason'
  | 'doc_status'
  | 'query'
  | 'insurer'
  | 'bin_location'
  | 'cover_factor'
  | 'days'
  | 'to_order_only'
  | 'cheque_state';

export interface Choice {
  value: string;
  labelKey: string;
}

export type FilterField =
  /** A single business date (daily summary, balances as of a date). */
  | { kind: 'date'; key: 'date' | 'as_of' | 'from'; labelKey: string }
  /** From and To business dates (`from`, `to`). */
  | { kind: 'period' }
  /** A comparison period (`compare_from`, `compare_to`): both dates, or neither for no comparison. */
  | { kind: 'compare' }
  /** An amount in cents (`statement_balance`); a blank field keeps the previous amount. */
  | { kind: 'money'; key: 'statement_balance'; labelKey: string }
  /** A choice from the report's option list (`options[optionsKey]`), `''` = all. */
  | {
      kind: 'select';
      key: FilterKey;
      optionsKey: string;
      labelKey: string;
      allLabelKey: string;
      /** Whether the option values are ids (numbers) or names (text). */
      valueType: 'id' | 'text';
    }
  /** A fixed list of choices, the first of which is the "all" value of the field. */
  | { kind: 'choice'; key: FilterKey; labelKey: string; choices: Choice[] }
  /** Free text; Enter runs the report. */
  | {
      kind: 'text';
      key: 'query' | 'insurer' | 'bin_location' | 'user_code' | 'action' | 'entity';
      labelKey: string;
      placeholderKey: string;
    }
  /** A whole number with a minimum; Enter runs the report. */
  | {
      kind: 'number';
      key: 'cover_factor' | 'days';
      labelKey: string;
      min: number;
      /** The value the backend uses when the field is left blank. */
      fallback: number;
    }
  /** A yes/no switch that narrows the rows. */
  | { kind: 'toggle'; key: 'to_order_only'; labelKey: string };

const STATUS_ALL: Choice = { value: 'ALL', labelKey: 'report.filter.statusAll' };
const DOC_ALL: Choice = { value: '', labelKey: 'report.filter.statusAll' };
const ALL: Choice = { value: 'ALL', labelKey: 'report.filter.chequeStateAll' };

/** Return reason codes (F07-FR-006). */
export const RETURN_REASON_CHOICES: Choice[] = [
  { value: '', labelKey: 'report.filter.allReasons' },
  { value: 'WRONG_PART', labelKey: 'report.reason.WRONG_PART' },
  { value: 'DEFECTIVE', labelKey: 'report.reason.DEFECTIVE' },
  { value: 'NOT_NEEDED', labelKey: 'report.reason.NOT_NEEDED' },
  { value: 'WARRANTY', labelKey: 'report.reason.WARRANTY' },
  { value: 'OTHER', labelKey: 'report.reason.OTHER' },
];

const QUOTATION_CHOICES: Choice[] = [
  DOC_ALL,
  { value: 'DRAFT', labelKey: 'report.status.DRAFT' },
  { value: 'ISSUED', labelKey: 'report.status.ISSUED' },
  { value: 'CONVERTED', labelKey: 'report.status.CONVERTED' },
  { value: 'CANCELLED', labelKey: 'report.status.CANCELLED' },
];

const BILL_CHOICES: Choice[] = [
  DOC_ALL,
  { value: 'DRAFT', labelKey: 'report.status.DRAFT' },
  { value: 'ISSUED', labelKey: 'report.status.ISSUED' },
  { value: 'CANCELLED', labelKey: 'report.status.CANCELLED' },
];

/** Stock adjustment reasons (F05-FR-014). */
const ADJUST_REASON_CHOICES: Choice[] = [
  { value: '', labelKey: 'report.filter.allReasons' },
  { value: 'DAMAGED', labelKey: 'report.status.DAMAGED' },
  { value: 'LOST', labelKey: 'report.status.LOST' },
  { value: 'FOUND', labelKey: 'report.status.FOUND' },
  { value: 'WARRANTY_REPLACEMENT', labelKey: 'report.status.WARRANTY_REPLACEMENT' },
  { value: 'OWN_USE', labelKey: 'report.status.OWN_USE' },
  { value: 'OTHER', labelKey: 'report.status.OTHER' },
];

/** Post-dated cheques by due state (F18 §4 post-dated cheques register). */
const PDC_CHOICES: Choice[] = [
  ALL,
  { value: 'DUE_TODAY', labelKey: 'report.chequeState.DUE_TODAY' },
  { value: 'OVERDUE', labelKey: 'report.chequeState.OVERDUE' },
  { value: 'NEXT_7_DAYS', labelKey: 'report.chequeState.NEXT_7_DAYS' },
];

/** Customer cheques deposited, returned or cleared. */
const DEPOSITED_CHOICES: Choice[] = [
  ALL,
  { value: 'DEPOSITED', labelKey: 'report.status.DEPOSITED' },
  { value: 'RETURNED', labelKey: 'report.status.RETURNED' },
  { value: 'CLEARED', labelKey: 'report.status.CLEARED' },
];

/** Cheques issued to suppliers, by status. */
const ISSUED_CHOICES: Choice[] = [
  ALL,
  { value: 'ISSUED', labelKey: 'report.status.ISSUED' },
  { value: 'CLEARED', labelKey: 'report.status.CLEARED' },
  { value: 'RETURNED', labelKey: 'report.status.RETURNED' },
  { value: 'CANCELLED', labelKey: 'report.status.CANCELLED' },
  { value: 'CLOSED', labelKey: 'report.status.CLOSED' },
];

const PERIOD: FilterField = { kind: 'period' };
const AS_OF: FilterField = { kind: 'date', key: 'as_of', labelKey: 'report.filter.asOf' };
const COMPARE: FilterField = { kind: 'compare' };
const STATEMENT_BALANCE: FilterField = {
  kind: 'money',
  key: 'statement_balance',
  labelKey: 'report.filter.statementBalance',
};
const FIRST_MONTH: FilterField = {
  kind: 'date',
  key: 'from',
  labelKey: 'report.filter.firstMonth',
};

/** Accounts for the ledger and the books (GL account ids; the bank and cash lists for the books). */
const ACCOUNT: FilterField = {
  kind: 'select',
  key: 'account_id',
  optionsKey: 'accounts',
  labelKey: 'report.filter.account',
  allLabelKey: 'report.filter.chooseAccount',
  valueType: 'id',
};
const CASH_ACCOUNT: FilterField = {
  kind: 'select',
  key: 'account_id',
  optionsKey: 'cash_accounts',
  labelKey: 'report.filter.cashAccount',
  allLabelKey: 'report.filter.chooseCashAccount',
  valueType: 'id',
};
const BANK_ACCOUNT: FilterField = {
  kind: 'select',
  key: 'account_id',
  optionsKey: 'bank_accounts',
  labelKey: 'report.filter.bankAccount',
  allLabelKey: 'report.filter.chooseBankAccount',
  valueType: 'id',
};

const SUPPLIER: FilterField = {
  kind: 'select',
  key: 'supplier_id',
  optionsKey: 'suppliers',
  labelKey: 'report.filter.supplier',
  allLabelKey: 'report.filter.allSuppliers',
  valueType: 'id',
};

const CUSTOMER: FilterField = {
  kind: 'select',
  key: 'customer_id',
  optionsKey: 'customers',
  labelKey: 'report.filter.customer',
  allLabelKey: 'report.filter.allCustomers',
  valueType: 'id',
};

const MECHANIC: FilterField = {
  kind: 'select',
  key: 'mechanic_id',
  optionsKey: 'mechanics',
  labelKey: 'report.filter.mechanic',
  allLabelKey: 'report.filter.allMechanics',
  valueType: 'id',
};

const ITEM: FilterField = {
  kind: 'select',
  key: 'item_id',
  optionsKey: 'items',
  labelKey: 'report.filter.item',
  allLabelKey: 'report.filter.allItems',
  valueType: 'id',
};

const COUNT: FilterField = {
  kind: 'select',
  key: 'count_id',
  optionsKey: 'counts',
  labelKey: 'report.filter.count',
  allLabelKey: 'report.filter.latestCount',
  valueType: 'id',
};

const CATEGORY_FILTER: FilterField = {
  kind: 'select',
  key: 'category',
  optionsKey: 'categories',
  labelKey: 'report.filter.category',
  allLabelKey: 'report.filter.allCategories',
  valueType: 'text',
};

const MAKE: FilterField = {
  kind: 'select',
  key: 'make_id',
  optionsKey: 'makes',
  labelKey: 'report.filter.make',
  allLabelKey: 'report.filter.allMakes',
  valueType: 'id',
};

const VEHICLE_MODEL: FilterField = {
  kind: 'select',
  key: 'vehicle_model_id',
  optionsKey: 'vehicle_models',
  labelKey: 'report.filter.vehicleModel',
  allLabelKey: 'report.filter.allModels',
  valueType: 'id',
};

const BIN: FilterField = {
  kind: 'text',
  key: 'bin_location',
  labelKey: 'report.filter.bin',
  placeholderKey: 'report.filter.binPlaceholder',
};

const SALESPERSON: FilterField = {
  kind: 'select',
  key: 'salesperson_user_id',
  optionsKey: 'salespeople',
  labelKey: 'report.filter.salesperson',
  allLabelKey: 'report.filter.allSalespeople',
  valueType: 'id',
};

const COVER_FACTOR: FilterField = {
  kind: 'number',
  key: 'cover_factor',
  labelKey: 'report.filter.coverFactor',
  min: 1,
  fallback: 1,
};

const DAYS: FilterField = {
  kind: 'number',
  key: 'days',
  labelKey: 'report.filter.days',
  min: 0,
  fallback: 90,
};

const TO_ORDER: FilterField = {
  kind: 'toggle',
  key: 'to_order_only',
  labelKey: 'report.filter.toOrderOnly',
};

/** The filter fields of every catalogue report that the viewer can run. */
export const REPORT_FILTERS: Partial<Record<ReportId, FilterField[]>> = {
  daily_sales_summary: [
    { kind: 'date', key: 'date', labelKey: 'report.filter.date' },
    {
      kind: 'select',
      key: 'user_id',
      optionsKey: 'users',
      labelKey: 'report.filter.user',
      allLabelKey: 'report.filter.allUsers',
      valueType: 'id',
    },
  ],
  invoice_register: [
    PERIOD,
    {
      kind: 'choice',
      key: 'status',
      labelKey: 'report.filter.status',
      choices: [
        STATUS_ALL,
        { value: 'POSTED', labelKey: 'report.status.POSTED' },
        { value: 'VOID', labelKey: 'report.status.VOID' },
      ],
    },
    SALESPERSON,
    {
      kind: 'text',
      key: 'query',
      labelKey: 'report.filter.query',
      placeholderKey: 'report.filter.queryPlaceholder',
    },
  ],
  stock_valuation: [AS_OF, CATEGORY_FILTER],
  receivables_ageing: [AS_OF],
  sales_by_item: [
    PERIOD,
    CATEGORY_FILTER,
    MAKE,
    VEHICLE_MODEL,
    { ...SUPPLIER, labelKey: 'report.filter.preferredSupplier' },
  ],
  sales_by_category: [PERIOD],
  sales_by_make: [PERIOD],
  sales_by_customer: [PERIOD],
  sales_by_salesperson: [PERIOD],
  gross_profit_by_invoice: [PERIOD],
  sales_returns: [
    PERIOD,
    {
      kind: 'choice',
      key: 'reason',
      labelKey: 'report.filter.reason',
      choices: RETURN_REASON_CHOICES,
    },
  ],
  quotations: [
    PERIOD,
    {
      kind: 'choice',
      key: 'doc_status',
      labelKey: 'report.filter.status',
      choices: QUOTATION_CHOICES,
    },
    {
      kind: 'text',
      key: 'query',
      labelKey: 'report.filter.query',
      placeholderKey: 'report.filter.queryPlaceholder',
    },
  ],
  insurance_bills: [
    PERIOD,
    SALESPERSON,
    { kind: 'choice', key: 'doc_status', labelKey: 'report.filter.status', choices: BILL_CHOICES },
    {
      kind: 'text',
      key: 'insurer',
      labelKey: 'report.filter.insurer',
      placeholderKey: 'report.filter.insurerPlaceholder',
    },
  ],
  price_override_log: [
    PERIOD,
    {
      kind: 'select',
      key: 'user_id',
      optionsKey: 'users',
      labelKey: 'report.filter.user',
      allLabelKey: 'report.filter.allUsers',
      valueType: 'id',
    },
  ],
  grn_register: [PERIOD, SUPPLIER],
  purchases_by_supplier: [PERIOD, SUPPLIER],
  purchases_by_item: [PERIOD, SUPPLIER],
  purchases_by_category: [PERIOD, SUPPLIER],
  purchase_returns: [PERIOD, SUPPLIER],
  price_change: [PERIOD],
  // Stock (F18 §4 stock catalogue)
  price_list: [
    CATEGORY_FILTER,
    MAKE,
    VEHICLE_MODEL,
    {
      kind: 'text',
      key: 'query',
      labelKey: 'report.filter.query',
      placeholderKey: 'report.filter.partPlaceholder',
    },
    BIN,
  ],
  stock_balance: [AS_OF, CATEGORY_FILTER, MAKE, BIN],
  reorder: [CATEGORY_FILTER, MAKE, VEHICLE_MODEL, SUPPLIER, BIN],
  sales_velocity: [
    PERIOD,
    CATEGORY_FILTER,
    MAKE,
    VEHICLE_MODEL,
    { ...SUPPLIER, labelKey: 'report.filter.preferredSupplier' },
    COVER_FACTOR,
    TO_ORDER,
  ],
  item_stock_ledger: [ITEM, PERIOD],
  negative_stock: [AS_OF],
  slow_moving_stock: [AS_OF, DAYS],
  stock_count_variance: [COUNT],
  stock_adjustments_register: [
    PERIOD,
    {
      kind: 'choice',
      key: 'reason',
      labelKey: 'report.filter.reason',
      choices: ADJUST_REASON_CHOICES,
    },
  ],
  // Customers (F10, F11)
  customer_list: [
    {
      kind: 'text',
      key: 'query',
      labelKey: 'report.filter.query',
      placeholderKey: 'report.filter.customerPlaceholder',
    },
  ],
  customer_balances: [AS_OF, CUSTOMER],
  open_invoices: [AS_OF, CUSTOMER],
  customer_statement: [CUSTOMER, PERIOD],
  receipts_register: [PERIOD, CUSTOMER],
  overdue_follow_up: [AS_OF, CUSTOMER],
  postdated_cheques_register: [
    {
      kind: 'choice',
      key: 'cheque_state',
      labelKey: 'report.filter.chequeState',
      choices: PDC_CHOICES,
    },
    CUSTOMER,
  ],
  deposited_returned_cheques: [
    PERIOD,
    CUSTOMER,
    {
      kind: 'choice',
      key: 'cheque_state',
      labelKey: 'report.filter.chequeState',
      choices: DEPOSITED_CHOICES,
    },
  ],
  // Suppliers (F12)
  supplier_balances: [SUPPLIER],
  supplier_overdue: [AS_OF, SUPPLIER],
  supplier_outstanding_invoices: [AS_OF, SUPPLIER],
  supplier_ageing: [AS_OF, SUPPLIER],
  supplier_statement: [SUPPLIER, PERIOD],
  payments_register: [PERIOD, SUPPLIER],
  payment_proposal: [{ kind: 'date', key: 'as_of', labelKey: 'report.filter.dueBy' }, SUPPLIER],
  issued_cheques: [
    PERIOD,
    SUPPLIER,
    {
      kind: 'choice',
      key: 'cheque_state',
      labelKey: 'report.filter.chequeState',
      choices: ISSUED_CHOICES,
    },
  ],
  // Mechanics (F15)
  commission_statement: [MECHANIC, PERIOD],
  commission_summary: [PERIOD],
  sales_by_mechanic: [PERIOD],
  // Accounts (F16 GL, F17 tax)
  trial_balance: [PERIOD],
  profit_and_loss: [PERIOD, COMPARE],
  balance_sheet: [AS_OF],
  account_ledger: [ACCOUNT, PERIOD],
  day_book: [PERIOD],
  voucher_register: [PERIOD],
  cash_book: [CASH_ACCOUNT, PERIOD],
  bank_book: [BANK_ACCOUNT, PERIOD],
  bank_reconciliation_report: [BANK_ACCOUNT, AS_OF, STATEMENT_BALANCE],
  monthly_comparison: [FIRST_MONTH],
  tax_output: [PERIOD],
  tax_input: [PERIOD],
  tax_summary: [PERIOD],
  turnover_levy: [PERIOD],
  // System (F21 audit, F20 backups, F22 import, integrity checks)
  audit_log: [
    PERIOD,
    {
      kind: 'text',
      key: 'query',
      labelKey: 'report.filter.auditSearch',
      placeholderKey: 'report.filter.queryPlaceholder',
    },
    {
      kind: 'text',
      key: 'user_code',
      labelKey: 'report.filter.auditUser',
      placeholderKey: 'report.filter.auditUserPlaceholder',
    },
    {
      kind: 'text',
      key: 'action',
      labelKey: 'report.filter.auditAction',
      placeholderKey: 'report.filter.auditActionPlaceholder',
    },
    {
      kind: 'text',
      key: 'entity',
      labelKey: 'report.filter.auditEntity',
      placeholderKey: 'report.filter.auditEntityPlaceholder',
    },
  ],
  backup_history: [],
  import_report: [],
  integrity_check_report: [],
};

/** The filter fields of a report (none for a report the viewer does not run yet). */
export function filterFields(reportId: string): FilterField[] {
  return (REPORT_FILTERS as Record<string, FilterField[] | undefined>)[reportId] ?? [];
}

/** The same calendar date `years` years earlier (29 February falls back to 28 February). */
export function shiftYears(ymd: Ymd, years: number): Ymd {
  const [y = 0, m = 1, d = 1] = ymd.split('-').map(Number);
  const year = y + years;
  const lastDay = new Date(Date.UTC(year, m, 0)).getUTCDate();
  const pad = (n: number, w = 2): string => String(n).padStart(w, '0');
  return `${pad(year, 4)}-${pad(m)}-${pad(Math.min(d, lastDay))}`;
}

/** The first day of the month `months` months before the business date's month. */
export function firstMonthBack(businessDate: Ymd, months: number): Ymd {
  const [y = 0, m = 1] = businessDate.split('-').map(Number);
  const index = y * 12 + (m - 1) - months;
  const year = Math.floor(index / 12);
  const month = (index % 12) + 1;
  return `${String(year).padStart(4, '0')}-${String(month).padStart(2, '0')}-01`;
}
