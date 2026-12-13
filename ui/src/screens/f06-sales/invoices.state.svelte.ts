import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  InvoiceSearchRequest,
  PrintKind,
  PrintPreviewResult,
  SalesInvoice,
  Ymd,
} from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';

export type InvoiceStatusFilter = 'ALL' | 'POSTED' | 'VOID';

export interface InvoiceFilters {
  query: string;
  from: Ymd;
  to: Ymd;
  status: InvoiceStatusFilter;
  customer_id: number | null;
  customer_name: string;
  min_amount: number;
  max_amount: number;
}

export function defaultFilters(businessDate: Ymd): InvoiceFilters {
  return {
    query: '',
    from: addDays(businessDate, -14),
    to: businessDate,
    status: 'ALL',
    customer_id: null,
    customer_name: '',
    min_amount: 0,
    max_amount: 0,
  };
}

/** Invoice list/search state (S12). Filters and cursor live in the tab so they survive a tab switch. */
export class InvoicesState {
  filters = $state<InvoiceFilters>(defaultFilters(''));
  rows = $state.raw<SalesInvoice[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  preview = $state.raw<PrintPreviewResult | null>(null);

  constructor(
    private readonly saved: Record<string, unknown>,
    private readonly businessDate: Ymd,
  ) {
    const base = defaultFilters(businessDate);
    const stored = saved.filters;
    if (stored && typeof stored === 'object') {
      this.filters = { ...base, ...(stored as Partial<InvoiceFilters>) };
    } else {
      this.filters = base;
    }
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
  }

  private request(): InvoiceSearchRequest {
    const f = this.filters;
    return {
      query: f.query.trim() === '' ? undefined : f.query.trim(),
      from: f.from || undefined,
      to: f.to || undefined,
      status: f.status === 'ALL' ? undefined : f.status,
      customer_id: f.customer_id ?? undefined,
      min_amount: f.min_amount > 0 ? f.min_amount : undefined,
      max_amount: f.max_amount > 0 ? f.max_amount : undefined,
      limit: 100,
    };
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.sales.search(this.request());
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.persist();
  }

  clearCustomer(): void {
    this.filters.customer_id = null;
    this.filters.customer_name = '';
  }

  async reprint(invoice: SalesInvoice, kind: PrintKind = 'DOT_MATRIX'): Promise<void> {
    try {
      this.preview = await api.sales.print({ invoice_id: invoice.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async switchPreview(kind: PrintKind): Promise<void> {
    const current = this.preview;
    if (!current) return;
    try {
      this.preview = await api.sales.preview({
        doc_type: 'SALES_INVOICE',
        doc_id: current.doc_id,
        kind,
      });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }
}
