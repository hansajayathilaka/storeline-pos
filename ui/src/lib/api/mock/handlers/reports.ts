import type {
  PrintPreviewResult,
  ReportCell,
  ReportColumn,
  ReportExportResult,
  ReportFilters,
  ReportPreset,
  ReportResult,
  ReportRow,
  SalesInvoice,
  Ymd,
} from '../../types';
import { addDays, formatDate } from '../../../format/date';
import { formatAmount } from '../../../format/money';
import { formatPct } from '../../../format/pct';
import { formatQty } from '../../../format/qty';
import { findReport, type ReportDef } from '../../../reports/catalogue';
import { computeAgeing } from '../rules/ar';
import { fifoValueFor, onHandAt } from '../rules/stock';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

const METRIC_LABELS: Record<string, string> = {
  'report.metric.netSales': 'Net sales',
  'report.metric.cashSales': 'Cash sales',
  'report.metric.creditSales': 'Credit sales',
  'report.metric.returns': 'Returns',
  'report.metric.cheques': 'Cheques',
  'report.metric.card': 'Card / transfer',
  'report.metric.receipts': 'Receipts on account',
  'report.metric.cashReceipts': 'Cash receipts',
  'report.metric.expectedCash': 'Expected cash',
};

const FILTER_LABELS: Record<string, string> = {
  'report.filter.date': 'Date',
  'report.filter.user': 'User',
  'report.filter.allUsers': 'All users',
  'report.filter.invoices': 'Invoices',
  'report.filter.from': 'From',
  'report.filter.to': 'To',
  'report.filter.status': 'Status',
  'report.filter.query': 'Search',
  'report.filter.salesperson': 'Salesperson',
  'report.filter.asOf': 'As of',
  'report.filter.category': 'Category',
};

const col = (
  key: string,
  labelKey: string,
  label: string,
  type: ReportColumn['type'],
): ReportColumn => ({ key, label_key: labelKey, label, type });

const STATUS_LABEL: Record<string, string> = { POSTED: 'Posted', VOID: 'Void' };

function formatCell(type: ReportColumn['type'], cell: ReportCell): string {
  if (cell === null || cell === undefined) return '';
  switch (type) {
    case 'money':
      return formatAmount(Number(cell));
    case 'qty':
      return formatQty(Number(cell));
    case 'pct':
      return formatPct(Number(cell));
    case 'date':
      return formatDate(String(cell));
    case 'status':
      return STATUS_LABEL[String(cell)] ?? String(cell);
    case 'label':
      return METRIC_LABELS[String(cell)] ?? String(cell);
    default:
      return String(cell);
  }
}

function defOrFail(id: string): ReportDef {
  const def = findReport(id);
  if (!def) fail('NOT_FOUND', 'That report does not exist.');
  if (!def.available) fail('NOT_FOUND', 'This report is not available yet.');
  return def;
}

function assertReportPermission(ctx: Ctx, def: ReportDef): void {
  requirePermission(ctx, ...def.permission);
}

function dateOr(dbDate: Ymd, value: Ymd | undefined): Ymd {
  return value && /^\d{4}-\d{2}-\d{2}$/.test(value) ? value : dbDate;
}

function tenderSum(invoice: SalesInvoice, kind: 'CASH' | 'CHEQUE' | 'CARD'): number {
  return invoice.tenders.reduce((a, t) => (t.kind === kind ? a + t.amount : a), 0);
}

function dailySales(ctx: Ctx, filters: ReportFilters): ReportResult {
  const user = requireSession(ctx);
  const all = ctx.permissions.includes('reports.sales');
  if (!all && !ctx.permissions.includes('reports.sales.own_day')) {
    fail('FORBIDDEN', 'You do not have permission to see sales summaries.');
  }
  const date = all ? dateOr(ctx.db.anchor_date, filters.date ?? filters.from) : ctx.db.anchor_date;
  const userId = all ? filters.user_id : user.id;
  const invoices = ctx.db.sales_invoices.filter(
    (i) =>
      i.status === 'POSTED' &&
      i.business_date === date &&
      (userId === undefined || i.salesperson_user_id === userId),
  );
  const receipts = ctx.db.receipts.filter(
    (r) => r.business_date === date && (userId === undefined || r.user_id === userId),
  );
  const cashSales = invoices.reduce((a, i) => a + tenderSum(i, 'CASH'), 0);
  const change = invoices.reduce((a, i) => a + i.totals.change_given, 0);
  const cashReceipts = receipts.reduce(
    (a, r) => a + r.tenders.reduce((s, t) => (t.kind === 'CASH' ? s + t.amount : s), 0),
    0,
  );
  const metrics: [string, number][] = [
    ['report.metric.netSales', invoices.reduce((a, i) => a + i.totals.net_total, 0)],
    ['report.metric.cashSales', cashSales],
    ['report.metric.creditSales', invoices.reduce((a, i) => a + i.totals.on_account, 0)],
    ['report.metric.returns', 0],
    ['report.metric.cheques', invoices.reduce((a, i) => a + tenderSum(i, 'CHEQUE'), 0)],
    ['report.metric.card', invoices.reduce((a, i) => a + tenderSum(i, 'CARD'), 0)],
    ['report.metric.receipts', receipts.reduce((a, r) => a + r.total, 0)],
    ['report.metric.cashReceipts', cashReceipts],
    ['report.metric.expectedCash', cashSales - change + cashReceipts],
  ];
  const rows: ReportRow[] = metrics.map(([key, value]) => ({
    key,
    cells: { metric: key, amount: value },
  }));
  const userOptions = ctx.db.users
    .filter((u) => u.is_active && (all || u.id === user.id))
    .map((u) => ({ value: u.id, label: u.full_name }));
  const userName =
    userId === undefined ? '' : (userOptions.find((u) => u.value === userId)?.label ?? '');
  return {
    report_id: 'daily_sales_summary',
    title_key: 'rep.name.daily_sales_summary',
    generated_at: new Date(ctx.now()).toISOString(),
    filters: [
      { label_key: 'report.filter.date', value: formatDate(date) },
      { label_key: 'report.filter.user', value: userName || 'All users' },
      { label_key: 'report.filter.invoices', value: String(invoices.length) },
    ],
    options: { users: userOptions },
    columns: [
      col('metric', 'report.col.metric', 'Measure', 'label'),
      col('amount', 'report.col.amount', 'Amount', 'money'),
    ],
    rows,
    // A daily summary is a list of measures; summing every measure double-counts the day.
    totals: {},
    can_export: ctx.permissions.includes('reports.export'),
    total_rows: rows.length,
  };
}

function invoiceRegister(ctx: Ctx, filters: ReportFilters): ReportResult {
  requirePermission(ctx, 'reports.sales');
  const to = dateOr(ctx.db.anchor_date, filters.to);
  const from = dateOr(addDays(to, -30), filters.from);
  const query = (filters.query ?? '').trim().toLowerCase();
  const salesperson = filters.salesperson_user_id;
  const status = filters.status ?? 'ALL';
  const invoices = ctx.db.sales_invoices
    .filter(
      (i) =>
        i.business_date >= from &&
        i.business_date <= to &&
        (status === 'ALL' || i.status === status) &&
        (salesperson === undefined || i.salesperson_user_id === salesperson) &&
        (query === '' ||
          `${i.number} ${i.customer_name} ${i.posted_by}`.toLowerCase().includes(query)),
    )
    .slice()
    .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
  const rows: ReportRow[] = invoices.map((i) => ({
    key: String(i.id),
    cells: {
      date: i.business_date,
      number: i.number,
      customer: i.customer_name,
      salesperson: i.posted_by,
      mechanic: i.mechanic_id === null ? '' : `#${i.mechanic_id}`,
      net: i.totals.net_total,
      paid: i.totals.paid_total,
      on_account: i.totals.on_account,
      status: i.status,
    },
  }));
  // `drill` is set after construction to keep the literal tidy for the compiler.
  for (const row of rows) {
    const id = Number(row.key);
    row.drill = { screen: 'sales.invoice.view', params: { id } };
  }
  const salespeople = ctx.db.users
    .filter((u) => u.is_active)
    .map((u) => ({ value: u.id, label: u.full_name }));
  return {
    report_id: 'invoice_register',
    title_key: 'rep.name.invoice_register',
    generated_at: new Date(ctx.now()).toISOString(),
    filters: [
      { label_key: 'report.filter.from', value: formatDate(from) },
      { label_key: 'report.filter.to', value: formatDate(to) },
      {
        label_key: 'report.filter.status',
        value: status === 'ALL' ? 'All' : (STATUS_LABEL[status] ?? status),
      },
    ],
    options: { salespeople },
    columns: [
      col('date', 'report.col.date', 'Date', 'date'),
      col('number', 'report.col.number', 'Number', 'mono'),
      col('customer', 'report.col.customer', 'Customer', 'text'),
      col('salesperson', 'report.col.salesperson', 'Salesperson', 'text'),
      col('mechanic', 'report.col.mechanic', 'Mechanic', 'text'),
      col('net', 'report.col.net', 'Net', 'money'),
      col('paid', 'report.col.paid', 'Paid', 'money'),
      col('on_account', 'report.col.on_account', 'On account', 'money'),
      col('status', 'report.col.status', 'Status', 'status'),
    ],
    rows,
    totals: {
      net: invoices.reduce((a, i) => a + i.totals.net_total, 0),
      paid: invoices.reduce((a, i) => a + i.totals.paid_total, 0),
      on_account: invoices.reduce((a, i) => a + i.totals.on_account, 0),
    },
    can_export: ctx.permissions.includes('reports.export'),
    total_rows: invoices.length,
  };
}

function stockValuation(ctx: Ctx, filters: ReportFilters): ReportResult {
  requirePermission(ctx, 'reports.profit');
  const asOf = dateOr(ctx.db.anchor_date, filters.as_of);
  const seeCost = ctx.permissions.includes('items.view_cost');
  const category = filters.category;
  const allItems = ctx.db.items.filter((i) => i.is_active && i.is_stock);
  const items = allItems
    .filter((i) => category === undefined || i.category === category)
    .slice()
    .sort((a, b) => a.code.localeCompare(b.code));
  const rows: ReportRow[] = items.map((i) => ({
    key: String(i.id),
    drill: { screen: 'stock.history', params: { id: i.id, item_id: i.id } },
    cells: {
      code: i.code,
      description: i.description,
      category: i.category,
      qty: onHandAt(ctx.db, i.id, asOf),
      ...(seeCost ? { value: fifoValueFor(ctx.db, i.id, asOf) } : {}),
    },
  }));
  const categories = [...new Set(allItems.map((i) => i.category))].sort().map((c) => ({
    value: c,
    label: c,
  }));
  const columns = [
    col('code', 'report.col.code', 'Code', 'mono'),
    col('description', 'report.col.description', 'Description', 'text'),
    col('category', 'report.col.category', 'Category', 'text'),
    col('qty', 'report.col.qty', 'Quantity', 'qty'),
  ];
  if (seeCost) columns.push(col('value', 'report.col.value', 'Value', 'money'));
  return {
    report_id: 'stock_valuation',
    title_key: 'rep.name.stock_valuation',
    generated_at: new Date(ctx.now()).toISOString(),
    filters: [
      { label_key: 'report.filter.asOf', value: formatDate(asOf) },
      { label_key: 'report.filter.category', value: category ?? 'All' },
    ],
    options: { categories },
    columns,
    rows,
    totals: {
      qty: rows.reduce((a, r) => a + Number(r.cells['qty'] ?? 0), 0),
      ...(seeCost ? { value: rows.reduce((a, r) => a + Number(r.cells['value'] ?? 0), 0) } : {}),
    },
    can_export: ctx.permissions.includes('reports.export'),
    total_rows: rows.length,
  };
}

function receivablesAgeing(ctx: Ctx, filters: ReportFilters): ReportResult {
  requirePermission(ctx, 'reports.sales');
  const asOf = dateOr(ctx.db.anchor_date, filters.as_of);
  const bucketsSetting = ctx.db.settings.find((s) => s.key === 'ageing.buckets');
  const boundaries = Array.isArray(bucketsSetting?.value)
    ? (bucketsSetting.value as number[])
    : [30, 60, 90, 120];
  const ageing = computeAgeing(ctx.db, asOf, boundaries);
  const rows: ReportRow[] = ageing.rows.map((r) => ({
    key: String(r.customer_id),
    drill: { screen: 'customers.card', params: { id: r.customer_id } },
    cells: {
      customer: `${r.code} · ${r.name}`,
      ...r.buckets,
      total: r.total,
    },
  }));
  const columns: ReportColumn[] = [
    col('customer', 'report.col.customer', 'Customer', 'text'),
    ...ageing.buckets.map((b) => col(b.key, `report.col.${b.key}`, b.key, 'money')),
    col('total', 'report.col.total', 'Total', 'money'),
  ];
  return {
    report_id: 'receivables_ageing',
    title_key: 'rep.name.receivables_ageing',
    generated_at: new Date(ctx.now()).toISOString(),
    filters: [{ label_key: 'report.filter.asOf', value: formatDate(asOf) }],
    options: {},
    columns,
    rows,
    totals: { ...ageing.totals, total: ageing.grand_total },
    can_export: ctx.permissions.includes('reports.export'),
    total_rows: rows.length,
  };
}

function runReport(ctx: Ctx, id: string, filters: ReportFilters): ReportResult {
  const def = defOrFail(id);
  assertReportPermission(ctx, def);
  switch (def.id) {
    case 'daily_sales_summary':
      return dailySales(ctx, filters);
    case 'invoice_register':
      return invoiceRegister(ctx, filters);
    case 'stock_valuation':
      return stockValuation(ctx, filters);
    case 'receivables_ageing':
      return receivablesAgeing(ctx, filters);
    default:
      // The browser prototype keeps four sample reports; the other catalogue reports run on the
      // desktop backend, which the prototype does not have.
      fail('NOT_FOUND', 'This report runs on the desktop backend, not in the browser prototype.');
  }
}

function csvEscape(value: string): string {
  return /[",\n]/.test(value) ? `"${value.replace(/"/g, '""')}"` : value;
}

function toCsv(result: ReportResult): string {
  const head = result.columns.map((c) => csvEscape(c.label)).join(',');
  const lines = result.rows.map((row) =>
    result.columns.map((c) => csvEscape(formatCell(c.type, row.cells[c.key] ?? null))).join(','),
  );
  const totals = result.columns
    .map((c) => {
      const value = result.totals[c.key];
      if (value === undefined || value === null) return '';
      return csvEscape(formatCell(c.type, value));
    })
    .join(',');
  return [head, ...lines, totals].join('\n');
}

function previewLines(ctx: Ctx, result: ReportResult, title: string): PrintPreviewResult {
  const width = 100;
  const lines: string[] = [];
  const push = (s = ''): void => {
    lines.push(s.slice(0, width).padEnd(width));
  };
  const centre = (s: string): string => {
    if (s.length >= width) return s.slice(0, width);
    return `${' '.repeat(Math.floor((width - s.length) / 2))}${s}`;
  };
  push(centre(ctx.db.company.business_name.toUpperCase()));
  if (ctx.db.company.tagline) push(centre(ctx.db.company.tagline));
  push();
  push(centre(title.toUpperCase()));
  push();
  push(
    result.filters
      .map((f) => `${FILTER_LABELS[f.label_key] ?? f.label_key}: ${f.value}`)
      .join('   '),
  );
  push();
  // Column widths: first text column takes the slack, numeric columns are right aligned.
  const widths = result.columns.map((c) => {
    if (c.type === 'text' || c.type === 'mono') return 24;
    if (c.type === 'money') return 14;
    if (c.type === 'date') return 12;
    if (c.type === 'qty') return 10;
    if (c.type === 'status') return 8;
    return 12;
  });
  const header = result.columns
    .map((c, i) => {
      const w = widths[i] ?? 12;
      const right = !['text', 'mono', 'date'].includes(c.type);
      return right ? c.label.slice(0, w).padStart(w) : c.label.slice(0, w).padEnd(w);
    })
    .join(' ');
  push(header);
  push('-'.repeat(width));
  for (const row of result.rows) {
    push(
      result.columns
        .map((c, i) => {
          const w = widths[i] ?? 12;
          const text = formatCell(c.type, row.cells[c.key] ?? null);
          const right = !['text', 'mono', 'date'].includes(c.type);
          return right ? text.slice(0, w).padStart(w) : text.slice(0, w).padEnd(w);
        })
        .join(' '),
    );
  }
  push('-'.repeat(width));
  push(
    result.columns
      .map((c, i) => {
        const w = widths[i] ?? 12;
        const value = result.totals[c.key];
        const text = value === undefined || value === null ? '' : formatCell(c.type, value);
        const right = !['text', 'mono', 'date'].includes(c.type);
        return right ? text.slice(0, w).padStart(w) : text.slice(0, w).padEnd(w);
      })
      .join(' '),
  );
  push();
  push(centre('DEMO - NOT A REAL REPORT'));
  return {
    doc_type: 'REPORT',
    doc_id: 0,
    doc_no: title,
    kind: 'DOT_MATRIX',
    columns: width,
    title,
    copy_label: null,
    lines,
    prototype: true,
  };
}

export const reportsHandlers: HandlerTable = {
  report_run(ctx, req) {
    return structuredClone(runReport(ctx, req.report_id, req.filters));
  },

  report_export(ctx, req) {
    requirePermission(ctx, 'reports.export');
    const result = runReport(ctx, req.report_id, req.filters);
    if (req.format === 'XLSX') {
      // The XLSX file is built by the desktop backend; the prototype has no spreadsheet writer.
      fail('NOT_IMPLEMENTED', 'XLSX export is built by the desktop backend, not the prototype.');
    }
    return structuredClone<ReportExportResult>({
      report_id: req.report_id,
      format: 'CSV',
      filename: `${req.report_id}.csv`,
      mime: 'text/csv',
      encoding: 'TEXT',
      content: toCsv(result),
      row_count: result.rows.length,
    });
  },

  report_print(ctx, req) {
    const result = runReport(ctx, req.report_id, req.filters);
    const def = defOrFail(req.report_id);
    return previewLines(ctx, result, def.printTitle);
  },

  report_presets_list(ctx) {
    const user = requireSession(ctx);
    return structuredClone(ctx.db.report_presets.filter((p) => p.user_id === user.id));
  },

  report_presets_save(ctx, req) {
    const user = requireSession(ctx);
    const def = defOrFail(req.report_id);
    assertReportPermission(ctx, def);
    const name = req.name.trim();
    if (name === '') fail('VALIDATION', 'Enter a name for the saved view.', { field: 'name' });
    const preset: ReportPreset = {
      id: ctx.db.report_presets.reduce((a, p) => Math.max(a, p.id), 0) + 1,
      user_id: user.id,
      report_id: req.report_id,
      name,
      filters: structuredClone(req.filters),
    };
    ctx.db.report_presets.push(preset);
    return structuredClone(preset);
  },
};
