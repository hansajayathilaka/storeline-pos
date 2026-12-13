import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  Cheque,
  ChequeDueFilter,
  ChequeStatus,
  ChequesSearchRequest,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

export type ChequeDirectionFilter = 'ALL' | 'IN' | 'OUT';

export interface ChequeFilters {
  query: string;
  status: 'ALL' | ChequeStatus;
  direction: ChequeDirectionFilter;
  due: ChequeDueFilter;
}

export function defaultChequeFilters(): ChequeFilters {
  return { query: '', status: 'ALL', direction: 'ALL', due: 'ALL' };
}

export class ChequesState {
  filters = $state<ChequeFilters>(defaultChequeFilters());
  rows = $state.raw<Cheque[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  busy = $state(false);

  constructor(private readonly saved: Record<string, unknown>) {
    if (saved.filters && typeof saved.filters === 'object') {
      this.filters = { ...defaultChequeFilters(), ...(saved.filters as Partial<ChequeFilters>) };
    }
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
  }

  private request(): ChequesSearchRequest {
    const f = this.filters;
    return {
      query: f.query.trim() || undefined,
      status: f.status === 'ALL' ? undefined : f.status,
      direction: f.direction === 'ALL' ? undefined : f.direction,
      due: f.due,
      limit: 200,
    };
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.cheques.search(this.request());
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

  current(): Cheque | undefined {
    return this.rows[this.cursor];
  }

  private async act(action: 'DEPOSIT' | 'CLEAR' | 'RETURN', reason?: string): Promise<boolean> {
    const cheque = this.current();
    if (!cheque) return false;
    this.busy = true;
    this.error = '';
    try {
      await api.cheques.action({
        cheque_id: cheque.id,
        action,
        ...(reason !== undefined ? { reason } : {}),
      });
      await this.run();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('cheques.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  deposit(): Promise<boolean> {
    return this.act('DEPOSIT');
  }
  clear(): Promise<boolean> {
    return this.act('CLEAR');
  }
  returnCheque(reason: string): Promise<boolean> {
    return this.act('RETURN', reason);
  }
}
