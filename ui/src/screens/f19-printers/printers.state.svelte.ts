import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  DocumentTemplate,
  PrintKind,
  PrintPreviewResult,
  PrinterSetup,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

export class PrintersState {
  setup = $state.raw<PrinterSetup | null>(null);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  preview = $state.raw<PrintPreviewResult | null>(null);
  selected = $state.raw<DocumentTemplate | null>(null);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
  }

  private persist(): void {
    this.saved.cursor = this.cursor;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.setup = await api.printers.setup();
      const templates = this.setup.templates;
      this.cursor = Math.min(this.cursor, Math.max(0, templates.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  templates(): DocumentTemplate[] {
    return this.setup?.templates ?? [];
  }

  setCursor(index: number): void {
    const list = this.templates();
    if (list.length === 0) return;
    this.cursor = Math.max(0, Math.min(list.length - 1, index));
    this.persist();
  }

  current(): DocumentTemplate | undefined {
    return this.templates()[this.cursor];
  }

  async previewTemplate(tpl: DocumentTemplate | undefined): Promise<void> {
    if (!tpl || !this.setup) return;
    this.selected = tpl;
    const kind: PrintKind = tpl.printer_kind === 'THERMAL' ? 'THERMAL' : 'DOT_MATRIX';
    try {
      if (tpl.doc_type === 'SALES_INVOICE' && this.setup.sample_invoice_id !== null) {
        this.preview = await api.sales.preview({
          doc_type: 'SALES_INVOICE',
          doc_id: this.setup.sample_invoice_id,
          kind,
          template_id: tpl.id,
        });
      } else if (tpl.doc_type === 'GRN' && this.setup.sample_grn_id !== null) {
        this.preview = await api.sales.preview({
          doc_type: 'GRN',
          doc_id: this.setup.sample_grn_id,
          kind,
          template_id: tpl.id,
        });
      } else {
        this.error = t('printers.noSample');
      }
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async switchPreview(kind: PrintKind): Promise<PrintPreviewResult> {
    const tpl = this.selected;
    if (!tpl || !this.setup) throw new Error('no template');
    if (tpl.doc_type === 'GRN' && this.setup.sample_grn_id !== null) {
      this.preview = await api.sales.preview({
        doc_type: 'GRN',
        doc_id: this.setup.sample_grn_id,
        kind,
      });
    } else if (this.setup.sample_invoice_id !== null) {
      this.preview = await api.sales.preview({
        doc_type: 'SALES_INVOICE',
        doc_id: this.setup.sample_invoice_id,
        kind,
      });
    }
    if (!this.preview) throw new Error('no preview');
    return this.preview;
  }

  closePreview(): void {
    this.preview = null;
  }
}
