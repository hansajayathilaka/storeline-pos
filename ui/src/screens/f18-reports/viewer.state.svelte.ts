import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  PrintKind,
  PrintPreviewResult,
  ReportExportResult,
  ReportFilters,
  ReportId,
  ReportPreset,
  ReportResult,
} from '../../lib/api/types';
import {
  filterFields,
  firstMonthBack,
  shiftYears,
  type FilterKey,
} from '../../lib/reports/filters';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';
import { moduleOn } from '../../lib/shell/modules';

/**
 * The filters a report opens with (F18-FR-001): a period report covers the last 30 days up
 * to the business date; a single-date report uses the business date.
 */
export function defaultFilters(reportId: ReportId, businessDate: string): ReportFilters {
  const out: ReportFilters = {};
  for (const field of filterFields(reportId)) {
    if (field.kind === 'period') {
      out.from = addDays(businessDate, -30);
      out.to = businessDate;
    } else if (field.kind === 'date' && field.key === 'from') {
      // A monthly report opens on the first month of its twelve (the business month and the eleven before).
      out.from = firstMonthBack(businessDate, 11);
    } else if (field.kind === 'date') {
      out[field.key] = businessDate;
    } else if (field.kind === 'compare') {
      // The comparison opens on the same period a year earlier (the period above it, shifted).
      out.compare_from = shiftYears(out.from ?? businessDate, -1);
      out.compare_to = shiftYears(out.to ?? businessDate, -1);
    }
  }
  if (reportId === 'invoice_register') out.status = 'ALL';
  return out;
}

/** A saved vehicle filter must not narrow a report whose vehicle filter is hidden. */
function usable(filters: ReportFilters): ReportFilters {
  if (moduleOn('vehicles')) return filters;
  const out = { ...filters };
  delete out.vehicle_model_id;
  return out;
}

/** The row counts a page can show (F18-FR-001). */
export const PAGE_SIZES = [50, 100, 200, 500] as const;

export class ReportViewerState {
  filters = $state<ReportFilters>({});
  result = $state.raw<ReportResult | null>(null);
  presets = $state.raw<ReportPreset[]>([]);
  loading = $state(false);
  exporting = $state(false);
  error = $state('');
  cursor = $state(0);
  preview = $state.raw<PrintPreviewResult | null>(null);
  /** The page on screen (1-based) and its size (F18-FR-001). Export and print take every row. */
  page = $state(1);
  pageSize = $state<number>(PAGE_SIZES[1]);

  readonly reportId: ReportId;

  constructor(
    private readonly saved: Record<string, unknown>,
    reportId: string,
    private readonly businessDate: string,
  ) {
    this.reportId = reportId as ReportId;
    const stored = saved.filters;
    if (stored && typeof stored === 'object') {
      this.filters = {
        ...defaultFilters(this.reportId, businessDate),
        ...usable(stored as ReportFilters),
      };
    } else {
      this.filters = defaultFilters(this.reportId, businessDate);
    }
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.result = await api.reports.run({
        report_id: this.reportId,
        filters: this.filters,
        page: this.page,
        page_size: this.pageSize,
      });
      this.cursor = Math.min(this.cursor, Math.max(0, this.result.rows.length - 1));
      this.persist();
    } catch (e) {
      console.error('report run failed', e);
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  /** Sets one filter field; `undefined` clears it (the report's "all" value). */
  setFilter(key: FilterKey, value: string | number | boolean | undefined): void {
    (this.filters as Record<string, unknown>)[key] = value;
    this.page = 1;
  }

  /** Pages in the report at the current page size (at least one, even when empty). */
  get pageCount(): number {
    const total = this.result?.total_rows ?? this.result?.rows.length ?? 0;
    return Math.max(1, Math.ceil(total / this.pageSize));
  }

  /** Shows another page of the same filters (clamped to the pages there are). */
  setPage(page: number): void {
    this.page = Math.max(1, Math.min(this.pageCount, Math.floor(page)));
    void this.run();
  }

  /** Changes the rows per page and returns to the first page. */
  setPageSize(size: number): void {
    this.pageSize = size;
    this.page = 1;
    void this.run();
  }

  setCursor(index: number): void {
    const rows = this.result?.rows ?? [];
    if (rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(rows.length - 1, index));
    this.persist();
  }

  async exportReport(format: 'CSV' | 'XLSX'): Promise<ReportExportResult | null> {
    this.exporting = true;
    this.error = '';
    try {
      return await api.reports.export({ report_id: this.reportId, filters: this.filters, format });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    } finally {
      this.exporting = false;
    }
  }

  async print(kind: PrintKind = 'DOT_MATRIX'): Promise<PrintPreviewResult | null> {
    try {
      this.preview = await api.reports.print({
        report_id: this.reportId,
        filters: this.filters,
        kind,
      });
      return this.preview;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async loadPresets(): Promise<void> {
    try {
      const all = await api.reports.presets();
      this.presets = all.filter((p) => p.report_id === this.reportId);
    } catch {
      this.presets = [];
    }
  }

  applyPreset(id: number): void {
    const preset = this.presets.find((p) => p.id === id);
    if (!preset) return;
    this.filters = {
      ...defaultFilters(this.reportId, this.businessDate),
      ...usable(preset.filters),
    };
    this.page = 1;
    void this.run();
  }

  async savePreset(name: string): Promise<boolean> {
    try {
      const preset = await api.reports.savePreset({
        report_id: this.reportId,
        name,
        filters: $state.snapshot(this.filters) as ReportFilters,
      });
      this.presets = [...this.presets, preset];
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return false;
    }
  }
}
