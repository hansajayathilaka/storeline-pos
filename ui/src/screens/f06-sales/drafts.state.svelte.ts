import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { SavedDraft } from '../../lib/api/types';
import { t } from '../../lib/i18n';

export class DraftsState {
  drafts = $state.raw<SavedDraft[]>([]);
  loading = $state(true);
  error = $state('');
  cursor = $state(0);

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.drafts = await api.sales.listDrafts();
      this.cursor = Math.min(this.cursor, Math.max(0, this.drafts.length - 1));
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }
}
