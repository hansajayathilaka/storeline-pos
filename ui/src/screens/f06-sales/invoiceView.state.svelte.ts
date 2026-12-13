import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { PrintKind, PrintPreviewResult, SalesInvoice } from '../../lib/api/types';
import { t } from '../../lib/i18n';

function newUuid(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `void-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

/** Read-only posted invoice (S13). Void writes a reversal and marks the invoice VOID (F06-FR-033). */
export class InvoiceViewState {
  invoice = $state.raw<SalesInvoice | null>(null);
  loading = $state(true);
  error = $state('');
  busy = $state(false);
  preview = $state.raw<PrintPreviewResult | null>(null);

  constructor(
    private readonly invoiceId: number,
    private readonly saved: Record<string, unknown>,
  ) {
    if (typeof saved.void_request_id !== 'string') saved.void_request_id = newUuid();
  }

  private get voidRequestId(): string {
    return typeof this.saved.void_request_id === 'string' ? this.saved.void_request_id : newUuid();
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.invoice = await api.sales.get({ id: this.invoiceId });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async reprint(kind: PrintKind = 'DOT_MATRIX'): Promise<void> {
    if (!this.invoice) return;
    try {
      this.preview = await api.sales.print({ invoice_id: this.invoice.id, kind });
      this.invoice = await api.sales.get({ id: this.invoice.id });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async switchPreview(kind: PrintKind): Promise<void> {
    const current = this.preview;
    if (!current) return;
    try {
      this.preview = await api.sales.preview({
        doc_type: 'SALES_INVOICE',
        doc_id: current.doc_id,
        kind,
      });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  /** Returns null on success, or a user-facing message. */
  async voidInvoice(reason: string): Promise<string | null> {
    if (!this.invoice) return t('common.loadFailed');
    this.busy = true;
    this.error = '';
    try {
      this.invoice = await api.sales.void({
        invoice_id: this.invoice.id,
        reason,
        client_request_id: this.voidRequestId,
      });
      this.saved.void_request_id = newUuid();
      return null;
    } catch (e) {
      return isApiError(e) ? e.message : t('view.voidFailed');
    } finally {
      this.busy = false;
    }
  }
}
