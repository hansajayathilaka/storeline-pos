import type { ReportId } from '../api/types';

/**
 * The filter panel of each report (F18-FR-001), as data: the viewer draws the fields in
 * order. A field names the filter it sets; the choices and the option lists come from the
 * report result (`options`) or from the constants here. Every visible word is an i18n key.
 */
export type FilterKey =
  | 'from'
  | 'to'
  | 'date'
  | 'as_of'
  | 'user_id'
  | 'salesperson_user_id'
  | 'make_id'
  | 'vehicle_model_id'
  | 'supplier_id'
  | 'category'
  | 'status'
  | 'reason'
  | 'doc_status'
  | 'query'
  | 'insurer';

export interface Choice {
  value: string;
  labelKey: string;
}

export type FilterField =
  /** A single business date (daily summary, balances as of a date). */
  | { kind: 'date'; key: 'date' | 'as_of'; labelKey: string }
  /** From and To business dates (`from`, `to`). */
  | { kind: 'period' }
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
  | { kind: 'text'; key: 'query' | 'insurer'; labelKey: string; placeholderKey: string };

const STATUS_ALL: Choice = { value: 'ALL', labelKey: 'report.filter.statusAll' };
const DOC_ALL: Choice = { value: '', labelKey: 'report.filter.statusAll' };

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

const PERIOD: FilterField = { kind: 'period' };

const SUPPLIER: FilterField = {
  kind: 'select',
  key: 'supplier_id',
  optionsKey: 'suppliers',
  labelKey: 'report.filter.supplier',
  allLabelKey: 'report.filter.allSuppliers',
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

const SALESPERSON: FilterField = {
  kind: 'select',
  key: 'salesperson_user_id',
  optionsKey: 'salespeople',
  labelKey: 'report.filter.salesperson',
  allLabelKey: 'report.filter.allSalespeople',
  valueType: 'id',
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
  stock_valuation: [
    { kind: 'date', key: 'as_of', labelKey: 'report.filter.asOf' },
    CATEGORY_FILTER,
  ],
  receivables_ageing: [{ kind: 'date', key: 'as_of', labelKey: 'report.filter.asOf' }],
  sales_by_item: [
    PERIOD,
    CATEGORY_FILTER,
    {
      kind: 'select',
      key: 'make_id',
      optionsKey: 'makes',
      labelKey: 'report.filter.make',
      allLabelKey: 'report.filter.allMakes',
      valueType: 'id',
    },
    {
      kind: 'select',
      key: 'vehicle_model_id',
      optionsKey: 'vehicle_models',
      labelKey: 'report.filter.vehicleModel',
      allLabelKey: 'report.filter.allModels',
      valueType: 'id',
    },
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
};

/** The filter fields of a report (none for a report the viewer does not run yet). */
export function filterFields(reportId: string): FilterField[] {
  return (REPORT_FILTERS as Record<string, FilterField[] | undefined>)[reportId] ?? [];
}
