import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  GrnListRow,
  LabelCountOption,
  LabelSheetPreview,
  LabelSource,
  LabelTemplate,
  LabelsPrintResult,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** The sources a label sheet can come from (F14-FR-001). */
export type LabelSourceKind = 'GRN' | 'STOCK_COUNT' | 'PRICE_CHANGE' | 'ITEM';

const SOURCE_KINDS: readonly LabelSourceKind[] = ['GRN', 'STOCK_COUNT', 'PRICE_CHANGE', 'ITEM'];

function isoToday(): string {
  return new Date().toISOString().slice(0, 10);
}

function monthStart(): string {
  const d = new Date();
  return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-01`;
}

/** The choices of the labels screen, kept across tab switches. */
export class LabelsState {
  templates = $state.raw<LabelTemplate[]>([]);
  grns = $state.raw<GrnListRow[]>([]);
  counts = $state.raw<LabelCountOption[]>([]);
  sourceKind = $state<LabelSourceKind>('GRN');
  grnId = $state<number | null>(null);
  countId = $state<number | null>(null);
  periodFrom = $state(monthStart());
  periodTo = $state(isoToday());
  itemId = $state<number | null>(null);
  itemLabel = $state('');
  itemQty = $state(1);
  templateId = $state<number | null>(null);
  startPosition = $state(0);
  preview = $state.raw<LabelSheetPreview | null>(null);
  loading = $state(false);
  error = $state('');
  printing = $state(false);

  constructor(private readonly saved: Record<string, unknown>) {
    const kind = saved.sourceKind;
    if (typeof kind === 'string' && (SOURCE_KINDS as readonly string[]).includes(kind)) {
      this.sourceKind = kind as LabelSourceKind;
    }
    if (typeof saved.grnId === 'number') this.grnId = saved.grnId;
    if (typeof saved.countId === 'number') this.countId = saved.countId;
    if (typeof saved.itemId === 'number') this.itemId = saved.itemId;
    if (typeof saved.itemQty === 'number') this.itemQty = saved.itemQty;
    if (typeof saved.periodFrom === 'string') this.periodFrom = saved.periodFrom;
    if (typeof saved.periodTo === 'string') this.periodTo = saved.periodTo;
    if (typeof saved.templateId === 'number') this.templateId = saved.templateId;
    if (typeof saved.startPosition === 'number') this.startPosition = saved.startPosition;
  }

  private persist(): void {
    this.saved.sourceKind = this.sourceKind;
    this.saved.grnId = this.grnId;
    this.saved.countId = this.countId;
    this.saved.itemId = this.itemId;
    this.saved.itemQty = this.itemQty;
    this.saved.periodFrom = this.periodFrom;
    this.saved.periodTo = this.periodTo;
    this.saved.templateId = this.templateId;
    this.saved.startPosition = this.startPosition;
  }

  /** The source the screen shows, or null while the choice is incomplete or not valid. */
  source(): LabelSource | null {
    switch (this.sourceKind) {
      case 'GRN':
        return this.grnId === null ? null : { kind: 'GRN', id: this.grnId };
      case 'STOCK_COUNT':
        return this.countId === null ? null : { kind: 'STOCK_COUNT', id: this.countId };
      case 'PRICE_CHANGE':
        return this.periodFrom && this.periodTo && this.periodFrom <= this.periodTo
          ? { kind: 'PRICE_CHANGE', from: this.periodFrom, to: this.periodTo }
          : null;
      case 'ITEM':
        return this.itemId === null || !Number.isInteger(this.itemQty) || this.itemQty < 1
          ? null
          : { kind: 'ITEM', id: this.itemId, qty: this.itemQty };
    }
  }

  async init(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const [templates, grns, counts] = await Promise.all([
        api.labels.templates(),
        api.grn.search({ status: 'POSTED', limit: 100 }),
        api.labels.countsPosted(),
      ]);
      this.templates = templates;
      this.grns = grns;
      this.counts = counts;
      this.templateId ??=
        this.templates.find((tpl) => tpl.is_default)?.id ?? this.templates[0]?.id ?? null;
      this.grnId ??= this.grns[0]?.id ?? null;
      this.countId ??= this.counts[0]?.id ?? null;
      await this.refresh();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  /** Reload the template list (after the editor saved one). */
  async reloadTemplates(): Promise<void> {
    this.templates = await api.labels.templates();
    if (this.templateId === null || !this.templates.some((tpl) => tpl.id === this.templateId)) {
      this.templateId =
        this.templates.find((tpl) => tpl.is_default)?.id ?? this.templates[0]?.id ?? null;
    }
    await this.refresh();
  }

  async refresh(): Promise<void> {
    const source = this.source();
    if (source === null || this.templateId === null) {
      this.preview = null;
      this.persist();
      return;
    }
    this.loading = true;
    this.error = '';
    try {
      this.preview = await api.labels.preview({
        source,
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

  async setSourceKind(kind: LabelSourceKind): Promise<void> {
    this.sourceKind = kind;
    this.startPosition = 0;
    await this.refresh();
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

  async selectCount(id: number): Promise<void> {
    this.countId = id;
    await this.refresh();
  }

  async setPeriod(from: string, to: string): Promise<void> {
    this.periodFrom = from;
    this.periodTo = to;
    await this.refresh();
  }

  async pickItem(id: number, code: string): Promise<void> {
    this.itemId = id;
    this.itemLabel = code;
    await this.refresh();
  }

  async setItemQty(qty: number): Promise<void> {
    this.itemQty = Math.max(1, Math.floor(qty));
    await this.refresh();
  }

  async setStart(value: number): Promise<void> {
    this.startPosition = Math.max(0, Math.floor(value));
    await this.refresh();
  }

  async print(): Promise<LabelsPrintResult | null> {
    const source = this.source();
    if (source === null || this.templateId === null) return null;
    this.printing = true;
    try {
      return await api.labels.print({
        source,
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
