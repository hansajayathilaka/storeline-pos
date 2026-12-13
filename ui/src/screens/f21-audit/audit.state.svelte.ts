import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { AuditEntry, AuditFilter, Ymd } from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';

export interface AuditFilters extends AuditFilter {
  from: Ymd;
  to: Ymd;
}

export const AUDIT_ACTIONS = [
  'LOGIN',
  'CREATE',
  'UPDATE',
  'DEACTIVATE',
  'POST',
  'VOID',
  'PRINT',
  'SETTINGS',
  'BACKUP',
  'CONVERT',
  'DEPOSIT',
  'CLEAR',
  'RETURN',
] as const;

export const AUDIT_ENTITIES = [
  'invoice',
  'customer',
  'item',
  'grn',
  'setting',
  'user',
  'role',
  'receipt',
  'cheque',
  'sales_return',
  'quotation',
  'company',
  'number_series',
  'labels',
] as const;

export function defaultAuditFilters(businessDate: Ymd): AuditFilters {
  return {
    query: '',
    user_code: '',
    action: '',
    entity: '',
    from: addDays(businessDate, -14),
    to: businessDate,
  };
}

export class AuditState {
  filters = $state<AuditFilters>(defaultAuditFilters(''));
  rows = $state.raw<AuditEntry[]>([]);
  total = $state(0);
  offset = $state(0);
  limit = $state(50);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(
    private readonly saved: Record<string, unknown>,
    private readonly businessDate: Ymd,
  ) {
    const base = defaultAuditFilters(businessDate);
    this.filters =
      saved.filters && typeof saved.filters === 'object'
        ? { ...base, ...(saved.filters as Partial<AuditFilters>) }
        : base;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
  }

  async run(reset = true): Promise<void> {
    if (reset) {
      this.offset = 0;
      this.cursor = 0;
    }
    this.loading = true;
    this.error = '';
    try {
      const page = await api.audit.search({
        filter: {
          query: (this.filters.query ?? '').trim() || undefined,
          user_code: (this.filters.user_code ?? '').trim() || undefined,
          action: this.filters.action || undefined,
          entity: this.filters.entity || undefined,
          from: this.filters.from || undefined,
          to: this.filters.to || undefined,
        },
        limit: this.limit,
        offset: this.offset,
      });
      this.rows = page.rows;
      this.total = page.total;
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

  async next(): Promise<void> {
    if (this.offset + this.limit >= this.total) return;
    this.offset += this.limit;
    await this.run(false);
  }

  async prev(): Promise<void> {
    if (this.offset === 0) return;
    this.offset = Math.max(0, this.offset - this.limit);
    await this.run(false);
  }

  get page(): number {
    return Math.floor(this.offset / this.limit) + 1;
  }
  get pages(): number {
    return Math.max(1, Math.ceil(this.total / this.limit));
  }
}
