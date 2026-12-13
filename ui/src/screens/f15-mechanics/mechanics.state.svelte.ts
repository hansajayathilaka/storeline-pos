import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { MechanicCard, MechanicSummary } from '../../lib/api/types';
import { t } from '../../lib/i18n';

export type MechanicMode = 'list' | 'card';

export class MechanicsState {
  rows = $state.raw<MechanicSummary[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  mode = $state<MechanicMode>('list');
  card = $state.raw<MechanicCard | null>(null);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
    if (saved.mode === 'card' || saved.mode === 'list') this.mode = saved.mode;
  }

  private persist(): void {
    this.saved.cursor = this.cursor;
    this.saved.mode = this.mode;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.mechanics.overview();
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

  async open(index?: number): Promise<void> {
    const row = index === undefined ? this.rows[this.cursor] : this.rows[index];
    if (!row) return;
    try {
      this.card = await api.mechanics.card(row.mechanic.id);
      this.mode = 'card';
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  back(): void {
    this.mode = 'list';
    this.card = null;
    this.persist();
  }
}
