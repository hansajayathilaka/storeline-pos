import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { StockHistoryResult, Ymd } from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';

/** Item stock history state (S21, F05-FR-004). */
export class StockHistoryState {
  itemId = $state<number | null>(null);
  from = $state<Ymd>('');
  to = $state<Ymd>('');
  result = $state.raw<StockHistoryResult | null>(null);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
    params: Record<string, unknown> = {},
  ) {
    const id = params.item_id ?? saved.item_id;
    this.itemId = typeof id === 'number' ? id : null;
    if (this.itemId !== null) this.saved.item_id = this.itemId;
    const from = saved.from;
    const to = saved.to;
    this.from = typeof from === 'string' ? from : addDays(businessDate, -180);
    this.to = typeof to === 'string' ? to : businessDate;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.item_id = this.itemId;
    this.saved.from = this.from;
    this.saved.to = this.to;
    this.saved.cursor = this.cursor;
  }

  async select(itemId: number): Promise<void> {
    this.itemId = itemId;
    this.persist();
    await this.run();
  }

  async run(): Promise<void> {
    if (this.itemId === null) return;
    this.loading = true;
    this.error = '';
    try {
      this.result = await api.stock.history({
        item_id: this.itemId,
        from: this.from || undefined,
        to: this.to || undefined,
      });
      this.cursor = Math.min(this.cursor, Math.max(0, this.result.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    const len = this.result?.rows.length ?? 0;
    if (len === 0) return;
    this.cursor = Math.max(0, Math.min(len - 1, index));
    this.persist();
  }
}
