import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  DocumentTemplate,
  PrintKind,
  PrintLogRow,
  PrintPreviewResult,
  PrinterSetup,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** The print log rows the screen shows (F19-FR-009). */
const LOG_LIMIT = 50;

export class PrintersState {
  setup = $state.raw<PrinterSetup | null>(null);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);
  preview = $state.raw<PrintPreviewResult | null>(null);
  selected = $state.raw<DocumentTemplate | null>(null);
  log = $state.raw<PrintLogRow[]>([]);
  logError = $state('');
  /** The template editor: `null` when closed, else the template id it opens on (`null` for new). */
  editor = $state<{ id: number | null } | null>(null);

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
    await this.loadLog();
  }

  /** The newest print-log rows (F19-FR-009). A failure shows in the log panel only. */
  async loadLog(): Promise<void> {
    try {
      this.log = await api.printers.printLog({ limit: LOG_LIMIT });
      this.logError = '';
    } catch (e) {
      this.logError = isApiError(e) ? e.message : t('common.loadFailed');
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

  openEditor(id: number | null): void {
    this.editor = { id };
  }

  closeEditor(): void {
    this.editor = null;
  }

  /** A saved template: the list follows the new version, and the cursor moves to it. */
  async templateSaved(tpl: DocumentTemplate): Promise<void> {
    await this.run();
    const index = this.templates().findIndex((x) => x.id === tpl.id);
    if (index >= 0) this.setCursor(index);
  }

  async previewTemplate(tpl: DocumentTemplate | undefined): Promise<void> {
    if (!tpl || !this.setup) return;
    this.selected = tpl;
    // The bridge takes the printer kind from the template; the kind here is only the default.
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
