import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { SupplierCard } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Supplier card state (S22, F12-FR-002). */
export class SupplierCardState {
  card = $state.raw<SupplierCard | null>(null);
  loading = $state(true);
  error = $state('');

  constructor(private readonly supplierId: number) {}

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.card = await api.suppliers.card(this.supplierId);
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }
}
