import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { GrnListRow, PrintKind, PrintPreviewResult, Ymd } from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';

export type GrnStatusFilter = 'ALL' | 'DRAFT' | 'POSTED';

/** GRN list state (S23, F13-FR-008). */
export class GrnListState {
  query = $state('');
  supplierId = $state<number | null>(null);
  from = $state<Ymd>('');
  to = $state<Ymd>('');
  status = $state<GrnStatusFilter>('ALL');
  rows = $state.raw<GrnListRow[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  preview = $state.raw<PrintPreviewResult | null>(null);

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
  ) {
    this.from = typeof saved.from === 'string' ? saved.from : addDays(businessDate, -60);
    this.to = typeof saved.to === 'string' ? saved.to : businessDate;
    if (typeof saved.query === 'string') this.query = saved.query;
    if (typeof saved.supplierId === 'number') this.supplierId = saved.supplierId;
    if (typeof saved.status === 'string') this.status = saved.status as GrnStatusFilter;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.query = this.query;
    this.saved.supplierId = this.supplierId;
    this.saved.from = this.from;
    this.saved.to = this.to;
    this.saved.status = this.status;
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.grn.search({
        query: this.query.trim(),
        ...(this.supplierId !== null ? { supplier_id: this.supplierId } : {}),
        from: this.from || undefined,
        to: this.to || undefined,
        ...(this.status !== 'ALL' ? { status: this.status } : {}),
        limit: 200,
      });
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

  async printSelected(kind: PrintKind = 'DOT_MATRIX'): Promise<void> {
    const row = this.rows[this.cursor];
    if (!row || row.id === null) return;
    try {
      this.preview = await api.grn.print({ grn_id: row.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async switchPreview(kind: PrintKind): Promise<void> {
    if (!this.preview) return;
    await this.printSelected(kind);
  }
}
