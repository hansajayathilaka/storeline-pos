import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { CompanyProfile, PrintPreviewResult } from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** Company profile state (S27, F02-FR-001). Preview uses the live mock company row. */
export class CompanyState {
  draft = $state<CompanyProfile | null>(null);
  loading = $state(true);
  saving = $state(false);
  error = $state('');
  preview = $state.raw<PrintPreviewResult | null>(null);

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.draft = await api.admin.company();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async save(): Promise<boolean> {
    if (!this.draft) return false;
    if (this.draft.business_name.trim() === '') {
      this.error = t('company.nameRequired');
      return false;
    }
    this.saving = true;
    this.error = '';
    try {
      this.draft = await api.admin.updateCompany($state.snapshot(this.draft) as CompanyProfile);
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('company.saveFailed');
      return false;
    } finally {
      this.saving = false;
    }
  }

  async previewSample(): Promise<PrintPreviewResult | null> {
    this.error = '';
    try {
      const invoices = await api.sales.search({ query: '', limit: 1 });
      const invoice = invoices[0];
      if (!invoice) {
        this.error = t('company.noInvoice');
        return null;
      }
      this.preview = await api.sales.preview({
        doc_type: 'SALES_INVOICE',
        doc_id: invoice.id,
        kind: 'DOT_MATRIX',
      });
      return this.preview;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async switchPreview(kind: 'DOT_MATRIX' | 'THERMAL'): Promise<PrintPreviewResult> {
    const current = this.preview;
    if (!current) throw new Error('no preview');
    this.preview = await api.sales.preview({
      doc_type: 'SALES_INVOICE',
      doc_id: current.doc_id,
      kind,
    });
    return this.preview;
  }
}
