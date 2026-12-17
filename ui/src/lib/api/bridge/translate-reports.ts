// Pure translations for F18 reports and the dashboard: the report run, export and print, the presets,
// and the owner dashboard tiles. The backend DTOs are the generated types; the screens use the
// contract types. The routes make the calls; these functions only read and build shapes.
import type { BackendResponse } from './backend';
import { bridgeFault, notImplemented } from './backend';
import type { ReportFilters as BFilters } from '../generated/ReportFilters';
import type { ReportId as BReportId } from '../generated/ReportId';
import type {
  ReportCell,
  ReportDrill,
  ReportExportResult,
  ReportFilters,
  ReportId,
  ReportOption,
  ReportPreset,
  ReportResult,
} from '../contract/reports';
import type { PrintKind, PrintPreviewResult, SalesInvoice } from '../contract/documents';
import type { DashboardData, DashboardTile } from '../contract/dashboard';

type BResult = BackendResponse<'report_run'>;
type BOption = BResult['options'][string][number];
type BPresetList = BackendResponse<'report_presets_list'>;
type BPrint = BackendResponse<'report_print'>;
type BDashboard = BackendResponse<'dashboard_get'>;
type BDashboardTile = BDashboard['tiles'][number];
type BDrill = BResult['rows'][number]['drill'] & object;

/** The printed title of each report (the text print and preview name the report). */
const TITLES: Record<ReportId, string> = {
  daily_sales_summary: 'Daily sales summary',
  invoice_register: 'Invoice register',
  stock_valuation: 'Stock valuation',
  receivables_ageing: 'Receivables ageing',
  sales_by_item: 'Sales by item',
  sales_by_category: 'Sales by category',
  sales_by_make: 'Sales by make',
  sales_by_customer: 'Sales by customer',
  sales_by_salesperson: 'Sales by salesperson',
  gross_profit_by_invoice: 'Gross profit by invoice',
  sales_returns: 'Sales returns register',
  quotations: 'Quotations',
  insurance_bills: 'Insurance claim bills',
  price_override_log: 'Price override log',
  grn_register: 'GRN register',
  purchases_by_supplier: 'Purchases by supplier',
  purchases_by_item: 'Purchases by item',
  purchases_by_category: 'Purchases by category',
  purchase_returns: 'Purchase returns register',
  price_change: 'Price change report',
  price_list: 'Price list',
  stock_balance: 'Stock balance',
  reorder: 'Reorder report',
  sales_velocity: 'Sales velocity and order suggestion',
  item_stock_ledger: 'Item stock ledger',
  negative_stock: 'Negative stock exceptions',
  slow_moving_stock: 'Slow-moving stock',
  stock_count_variance: 'Stock count variance',
  stock_adjustments_register: 'Stock adjustments register',
  customer_list: 'Customer list',
  customer_balances: 'Customer balances',
  open_invoices: 'Open invoices',
  customer_statement: 'Customer statement',
  receipts_register: 'Receipts register',
  overdue_follow_up: 'Overdue follow-up',
  postdated_cheques_register: 'Post-dated cheques register',
  deposited_returned_cheques: 'Deposited and returned cheques',
  supplier_balances: 'Supplier balances',
  supplier_overdue: 'Supplier overdue balances',
  supplier_outstanding_invoices: 'Outstanding supplier invoices',
  supplier_ageing: 'Supplier ageing',
  supplier_statement: 'Supplier statement',
  payments_register: 'Payments register',
  payment_proposal: 'Payment proposal',
  issued_cheques: 'Issued cheques',
  commission_statement: 'Commission statement',
  commission_summary: 'Commission summary',
  sales_by_mechanic: 'Sales by mechanic',
  trial_balance: 'Trial balance',
  profit_and_loss: 'Profit and loss',
  balance_sheet: 'Balance sheet',
  account_ledger: 'Account ledger',
  day_book: 'Day book',
  voucher_register: 'Voucher register',
  cash_book: 'Cash book',
  bank_book: 'Bank book',
  bank_reconciliation_report: 'Bank reconciliation',
  monthly_comparison: 'Monthly comparison',
  tax_output: 'Tax output',
  tax_input: 'Tax input',
  tax_summary: 'Tax summary',
  turnover_levy: 'Turnover levy',
  audit_log: 'Audit log',
  backup_history: 'Backup history',
  import_report: 'Import report',
  integrity_check_report: 'Integrity check report',
};

/** A screen filter set as the backend filter set. Fields the backend does not take are dropped. */
export function filtersToBackend(f: ReportFilters): BFilters {
  const out: BFilters = {};
  if (f.from !== undefined) out.from = f.from;
  if (f.to !== undefined) out.to = f.to;
  if (f.as_of !== undefined) out.as_of = f.as_of;
  if (f.date !== undefined) out.date = f.date;
  if (f.user_id !== undefined) out.user_id = f.user_id;
  if (f.customer_id !== undefined) out.customer_id = f.customer_id;
  if (f.salesperson_user_id !== undefined) out.salesperson_user_id = f.salesperson_user_id;
  if (f.mechanic_id !== undefined) out.mechanic_id = f.mechanic_id;
  if (f.query !== undefined && f.query.trim() !== '') out.query = f.query.trim();
  if (f.status !== undefined) out.status = f.status;
  if (f.category !== undefined && f.category.trim() !== '') out.category = f.category.trim();
  if (f.make_id !== undefined) out.make_id = f.make_id;
  if (f.vehicle_model_id !== undefined) out.vehicle_model_id = f.vehicle_model_id;
  if (f.supplier_id !== undefined) out.supplier_id = f.supplier_id;
  if (f.reason !== undefined && f.reason !== '') out.reason = f.reason;
  if (f.doc_status !== undefined && f.doc_status !== '') out.doc_status = f.doc_status;
  if (f.insurer !== undefined && f.insurer.trim() !== '') out.insurer = f.insurer.trim();
  if (f.bin_location !== undefined && f.bin_location.trim() !== '') {
    out.bin_location = f.bin_location.trim();
  }
  if (f.cover_factor !== undefined) out.cover_factor = f.cover_factor;
  if (f.to_order_only === true) out.to_order_only = true;
  if (f.days !== undefined) out.days = f.days;
  if (f.count_id !== undefined) out.count_id = f.count_id;
  if (f.item_id !== undefined) out.item_id = f.item_id;
  if (f.cheque_state !== undefined && f.cheque_state !== '') out.cheque_state = f.cheque_state;
  if (f.account_id !== undefined) out.account_id = f.account_id;
  if (f.compare_from !== undefined && f.compare_to !== undefined) {
    out.compare_from = f.compare_from;
    out.compare_to = f.compare_to;
  }
  if (f.statement_balance !== undefined) out.statement_balance = f.statement_balance;
  if (f.user_code !== undefined && f.user_code.trim() !== '') out.user_code = f.user_code.trim();
  if (f.action !== undefined && f.action.trim() !== '') out.action = f.action.trim();
  if (f.entity !== undefined && f.entity.trim() !== '') out.entity = f.entity.trim();
  return out;
}

/** The backend report id for a screen report id; a report the backend does not serve is refused. */
export function reportIdToBackend(id: ReportId): BReportId {
  if (!(id in TITLES)) {
    throw bridgeFault('NOT_FOUND', `The report ${id} is not available yet.`, {
      field: 'report_id',
    });
  }
  return id;
}

function optionFromBackend(o: BOption): ReportOption | null {
  if (o.value === null) return null;
  return { value: o.value, label: o.label };
}

function optionsFromBackend(options: BResult['options']): Record<string, ReportOption[]> {
  const out: Record<string, ReportOption[]> = {};
  for (const [key, list] of Object.entries(options)) {
    out[key] = list.map(optionFromBackend).filter((o): o is ReportOption => o !== null);
  }
  return out;
}

/** A drill-down link: the screen and the parameters it opens with (a null parameter is left out). */
function drillFromBackend(d: BDrill): ReportDrill {
  const params: Record<string, string | number> = {};
  for (const [key, value] of Object.entries(d.params)) {
    if (value !== null) params[key] = value;
  }
  return { screen: d.screen, params };
}

/** The report run as the viewer shows it. */
export function reportResultFromBackend(res: BResult): ReportResult {
  const totals: Record<string, ReportCell> = {};
  for (const [key, value] of Object.entries(res.totals)) totals[key] = value;
  return {
    report_id: res.report_id,
    title_key: res.title_key,
    generated_at: res.generated_at,
    filters: res.filters,
    options: optionsFromBackend(res.options),
    columns: res.columns,
    rows: res.rows.map((r) => ({
      key: r.key,
      cells: { ...r.cells },
      ...(r.drill !== undefined ? { drill: drillFromBackend(r.drill) } : {}),
    })),
    totals,
    can_export: res.can_export,
    total_rows: res.total_rows,
    ...(res.page !== undefined ? { page: res.page } : {}),
    ...(res.page_size !== undefined ? { page_size: res.page_size } : {}),
  };
}

/** The file the backend built, as the viewer saves it (text for CSV, base64 for XLSX). */
export function exportFromBackend(res: BackendResponse<'report_export'>): ReportExportResult {
  return {
    report_id: res.report_id,
    format: res.format,
    filename: res.filename,
    mime: res.mime,
    encoding: res.encoding,
    content: res.content,
    row_count: res.row_count,
  };
}

/** The print kind the backend takes: a thermal printer or, by default, dot-matrix. */
export function printKindToBackend(kind: PrintKind | undefined): 'DOT_MATRIX' | 'THERMAL' {
  return kind === 'THERMAL' ? 'THERMAL' : 'DOT_MATRIX';
}

/**
 * The report print as the print preview shows it: the text lines of the layout. The report has no
 * document number; its preview is labelled with the report title.
 */
export function printPreviewFromBackend(
  res: BPrint,
  input: { reportId: ReportId; kind: 'DOT_MATRIX' | 'THERMAL' },
): PrintPreviewResult {
  if (res.format !== 'TEXT') {
    throw notImplemented(
      'report_print',
      'F18 report print: the layout is not a text layout, so the screen cannot show it.',
    );
  }
  const lines = res.content.replace(/\r?\n$/, '').split('\n');
  return {
    doc_type: 'REPORT',
    doc_id: 0,
    doc_no: '',
    kind: input.kind,
    columns: res.width,
    title: TITLES[input.reportId],
    copy_label: null,
    lines,
    prototype: false,
  };
}

export function presetsFromBackend(res: BPresetList): ReportPreset[] {
  return res.presets;
}

export function presetFromBackend(p: BackendResponse<'report_presets_save'>): ReportPreset {
  return p;
}

/** The owner dashboard tile as the screen shows it: text and datetime tiles carry their text. */
function tileFromBackend(t: BDashboardTile): DashboardTile {
  const textual = t.kind === 'text' || t.kind === 'datetime';
  return {
    key: t.key,
    kind: t.kind,
    value: textual ? (t.text ?? '') : t.value,
    ...(t.secondary !== undefined ? { secondary: t.secondary } : {}),
    tone: t.tone,
  };
}

/**
 * The dashboard as the screen shows it. `recent` is the signed-in user's latest invoices (the caller
 * reads them); a user without `reports.sales` sees only the invoices they sold.
 */
export function dashboardFromBackend(
  res: BDashboard,
  recent: SalesInvoice[],
  sellerId: number,
  permissions: string[],
): DashboardData {
  const canSeeAll = permissions.includes('reports.sales');
  return {
    business_date: res.business_date,
    tiles: res.tiles.map(tileFromBackend),
    recent_invoices: canSeeAll ? recent : recent.filter((i) => i.salesperson_user_id === sellerId),
  };
}
