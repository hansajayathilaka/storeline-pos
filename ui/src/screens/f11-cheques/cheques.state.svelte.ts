import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  Cheque,
  ChequeActionRequest,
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

/**
 * The result of one action. An approval the backend asks for (a cheque dated after the deposit day) is
 * an outcome of its own, carrying the draft deposit the approval is for; any other refusal is an error.
 */
export type ActionOutcome =
  | { ok: true }
  | { ok: false; approval: { depositId: number | undefined } }
  | { ok: false; error: string };

export class ChequesState {
  filters = $state<ChequeFilters>(defaultChequeFilters());
  rows = $state.raw<Cheque[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  busy = $state(false);
  /** Held cheques marked for one batch deposit (Space marks a row). */
  marked = $state.raw<number[]>([]);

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

  toggleMark(id: number): void {
    this.marked = this.marked.includes(id)
      ? this.marked.filter((m) => m !== id)
      : [...this.marked, id];
  }

  /** The held cheques a deposit takes: the marked ones, else the highlighted cheque if it is held. */
  depositTargets(): Cheque[] {
    const held = (c: Cheque): boolean => c.status === 'RECEIVED' || c.status === 'PDC';
    const marked = this.rows.filter((c) => this.marked.includes(c.id) && held(c));
    if (marked.length > 0) return marked;
    const current = this.current();
    return current && held(current) ? [current] : [];
  }

  /**
   * One cheque action. Refusals other than the early-deposit approval are shown in the panel. The
   * register is read again after a change, so the rows and the highlighted cheque stay right.
   */
  async perform(req: ChequeActionRequest): Promise<ActionOutcome> {
    this.busy = true;
    this.error = '';
    try {
      await api.cheques.action(req);
      await this.run();
      return { ok: true };
    } catch (e) {
      if (isApiError(e) && e.code === 'APPROVAL_REQUIRED') {
        const id = e.details?.['deposit_id'];
        return { ok: false, approval: { depositId: typeof id === 'number' ? id : undefined } };
      }
      this.error = isApiError(e) ? e.message : t('cheques.failed');
      return { ok: false, error: this.error };
    } finally {
      this.busy = false;
    }
  }
}
