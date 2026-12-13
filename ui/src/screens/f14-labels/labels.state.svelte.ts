import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  GrnListRow,
  LabelSheetPreview,
  LabelTemplate,
  LabelsPrintResult,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

export class LabelsState {
  templates = $state.raw<LabelTemplate[]>([]);
  grns = $state.raw<GrnListRow[]>([]);
  templateId = $state<number | null>(null);
  grnId = $state<number | null>(null);
  startPosition = $state(0);
  preview = $state.raw<LabelSheetPreview | null>(null);
  loading = $state(false);
  error = $state('');
  printing = $state(false);

  constructor(private readonly saved: Record<string, unknown>) {
    if (typeof saved.templateId === 'number') this.templateId = saved.templateId;
    if (typeof saved.grnId === 'number') this.grnId = saved.grnId;
    if (typeof saved.startPosition === 'number') this.startPosition = saved.startPosition;
  }

  private persist(): void {
    this.saved.templateId = this.templateId;
    this.saved.grnId = this.grnId;
    this.saved.startPosition = this.startPosition;
  }

  async init(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.templates = await api.labels.templates();
      const posted = await api.grn.search({ status: 'POSTED', limit: 100 });
      this.grns = posted;
      this.templateId ??=
        this.templates.find((tpl) => tpl.is_default)?.id ?? this.templates[0]?.id ?? null;
      this.grnId ??= this.grns[0]?.id ?? null;
      await this.refresh();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async refresh(): Promise<void> {
    if (this.grnId === null || this.templateId === null) {
      this.preview = null;
      return;
    }
    this.loading = true;
    this.error = '';
    try {
      this.preview = await api.labels.preview({
        grn_id: this.grnId,
        template_id: this.templateId,
        start_position: this.startPosition,
      });
      this.persist();
    } catch (e) {
      this.preview = null;
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async selectTemplate(id: number): Promise<void> {
    this.templateId = id;
    this.startPosition = 0;
    await this.refresh();
  }

  async selectGrn(id: number): Promise<void> {
    this.grnId = id;
    await this.refresh();
  }

  async setStart(value: number): Promise<void> {
    this.startPosition = Math.max(0, Math.floor(value));
    await this.refresh();
  }

  async print(): Promise<LabelsPrintResult | null> {
    if (this.grnId === null || this.templateId === null) return null;
    this.printing = true;
    try {
      return await api.labels.print({
        grn_id: this.grnId,
        template_id: this.templateId,
        start_position: this.startPosition,
      });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('labels.printFailed');
      return null;
    } finally {
      this.printing = false;
    }
  }
}
