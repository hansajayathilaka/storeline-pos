import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { ItemSearchHit } from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { moduleOn } from '../../lib/shell/modules';
import { searchFilters } from '../../lib/catalog/vehicles';

export type ItemColumn = 'make' | 'vehicles' | 'bin' | 'on_hand' | 'price' | 'cost';

export const DEFAULT_COLUMNS: Record<ItemColumn, boolean> = {
  make: true,
  vehicles: false,
  bin: true,
  on_hand: true,
  price: true,
  cost: true,
};

/** Item list state (S16, F04-FR-010). */
export class ItemsState {
  query = $state('');
  category = $state('');
  make = $state('');
  vehicle = $state('');
  inStock = $state(false);
  columns = $state<Record<ItemColumn, boolean>>({ ...DEFAULT_COLUMNS });
  rows = $state.raw<ItemSearchHit[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.query === 'string') this.query = saved.query;
    if (typeof saved.category === 'string') this.category = saved.category;
    if (typeof saved.make === 'string') this.make = saved.make;
    if (typeof saved.vehicle === 'string') this.vehicle = saved.vehicle;
    if (typeof saved.inStock === 'boolean') this.inStock = saved.inStock;
    if (saved.columns && typeof saved.columns === 'object') {
      this.columns = {
        ...DEFAULT_COLUMNS,
        ...(saved.columns as Partial<Record<ItemColumn, boolean>>),
      };
    }
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.query = this.query;
    this.saved.category = this.category;
    this.saved.make = this.make;
    this.saved.vehicle = this.vehicle;
    this.saved.inStock = this.inStock;
    this.saved.columns = $state.snapshot(this.columns);
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.items.search({
        query: this.query.trim(),
        limit: 200,
        ...searchFilters(this.category, this.make, moduleOn('vehicles') ? this.vehicle : ''),
        ...(this.inStock ? { in_stock_only: true } : {}),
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

  toggleColumn(column: ItemColumn): void {
    this.columns = { ...this.columns, [column]: !this.columns[column] };
    this.persist();
  }
}
