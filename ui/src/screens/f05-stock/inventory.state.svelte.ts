import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { StockOnHandRow } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Inventory list state (S20, F05 / F18 stock balance). */
export class InventoryState {
  query = $state('');
  category = $state('');
  make = $state('');
  lowOnly = $state(false);
  rows = $state.raw<StockOnHandRow[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.query === 'string') this.query = saved.query;
    if (typeof saved.category === 'string') this.category = saved.category;
    if (typeof saved.make === 'string') this.make = saved.make;
    if (typeof saved.lowOnly === 'boolean') this.lowOnly = saved.lowOnly;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.query = this.query;
    this.saved.category = this.category;
    this.saved.make = this.make;
    this.saved.lowOnly = this.lowOnly;
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.stock.onHand({
        query: this.query.trim() || undefined,
        ...(this.category !== '' ? { category: this.category } : {}),
        ...(this.make !== '' ? { make: this.make } : {}),
        ...(this.lowOnly ? { low_only: true } : {}),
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
}
