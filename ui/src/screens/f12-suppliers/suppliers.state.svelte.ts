import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { Supplier } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Supplier list state (S22, F12-FR-001/002). */
export class SuppliersState {
  query = $state('');
  rows = $state.raw<Supplier[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.query === 'string') this.query = saved.query;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.query = this.query;
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.suppliers.search({ query: this.query.trim(), limit: 200 });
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
