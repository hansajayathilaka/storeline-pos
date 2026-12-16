import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { DashboardData } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Where Enter on a tile goes (F18-FR-007 drill-down). Screens that do not exist yet open the "coming later" panel. */
export const TILE_TARGET: Record<string, string> = {
  sales_today: 'sales.daily_summary',
  sales_cash_credit: 'sales.daily_summary',
  gross_profit: 'reports.index',
  receipts_today: 'sales.daily_summary',
  cheques_due: 'cheques.register',
  low_stock: 'stock.inventory',
  negative_stock: 'stock.inventory',
  overdue_receivables: 'customers.list',
  receivables_total: 'customers.list',
  payables_week: 'suppliers.list',
  payables_total: 'suppliers.list',
  parked_drafts: 'sales.drafts',
  grn_drafts: 'grn.list',
  last_backup: 'settings.backup',
  cash_bank: 'accounts.books',
};

export class DashboardState {
  data = $state.raw<DashboardData | null>(null);
  loading = $state(true);
  error = $state('');
  /** Index of the tile that has the keyboard cursor; mirrored into the tab state. */
  private _cursor = $state(0);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this._cursor = saved.cursor;
  }

  get cursor(): number {
    return this._cursor;
  }
  set cursor(i: number) {
    this._cursor = i;
    this.saved.cursor = i;
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.data = await api.dashboard.get();
      this.cursor = Math.min(this.cursor, Math.max(0, this.data.tiles.length - 1));
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }
}
