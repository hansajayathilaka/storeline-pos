import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { DaySummary, Ymd } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Daily sales summary (S14, F06-FR-040). Cashiers get their own day only. */
export class DaySummaryState {
  data = $state.raw<DaySummary | null>(null);
  date = $state<Ymd>('');
  userId = $state<number | undefined>(undefined);
  loading = $state(false);
  error = $state('');

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
  ) {
    this.date = typeof saved.date === 'string' ? saved.date : businessDate;
    this.userId = typeof saved.user_id === 'number' ? saved.user_id : undefined;
  }

  private persist(): void {
    this.saved.date = this.date;
    this.saved.user_id = this.userId ?? null;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.data = await api.sales.daySummary({
        date: this.date || undefined,
        user_id: this.userId,
      });
      this.date = this.data.business_date;
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }
}
