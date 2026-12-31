import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { Customer, CustomerGroup } from '../../lib/api/types';
import { t } from '../../lib/i18n';

export type GroupFilter = CustomerGroup | 'ALL';

/** Customer list state (S18, F10 §5). */
export class CustomersState {
  query = $state('');
  group = $state<GroupFilter>('ALL');
  rows = $state.raw<Customer[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.query === 'string') this.query = saved.query;
    if (typeof saved.group === 'string') this.group = saved.group as GroupFilter;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  /** Null until read. After that a customer without a row owes nothing: zero balances are left out. */
  private balances: Map<number, { balance: number; overdue: number }> | null = null;

  /** What each customer owes. The search rows carry no balance (F10-FR-001). */
  async loadBalances(): Promise<void> {
    try {
      const res = await api.direct('ar_balances', {});
      this.balances = new Map(
        res.rows.map((r) => [r.customer_id, { balance: r.balance, overdue: r.overdue }]),
      );
      this.rows = this.rows.map((c) => this.withBalance(c));
    } catch {
      // No receivables permission, or the demo backend: the rows keep what the search gave.
    }
  }

  private withBalance(c: Customer): Customer {
    if (!this.balances) return c;
    return { ...c, ...(this.balances.get(c.id) ?? { balance: 0, overdue: 0 }) };
  }

  private persist(): void {
    this.saved.query = this.query;
    this.saved.group = this.group;
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const rows = await api.customers.search({
        query: this.query.trim(),
        group: this.group === 'ALL' ? undefined : this.group,
        limit: 200,
      });
      this.rows = rows.map((c) => this.withBalance(c));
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
