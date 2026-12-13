import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type { NumberSeries } from '../../lib/api/types';
import { t } from '../../lib/i18n';

interface SeriesEdit {
  prefix: string;
  next_number: number;
  padding: number;
  yearly_reset: boolean;
}

/** Number series rows (S29, F02-FR-002). Save refuses a next number at or below the last used. */
export class NumberSeriesState {
  rows = $state<NumberSeries[]>([]);
  edits = $state<Record<string, SeriesEdit>>({});
  loading = $state(true);
  saving = $state(false);
  error = $state('');

  get dirtyTypes(): string[] {
    return this.rows
      .filter((r) => {
        const e = this.edits[r.doc_type];
        if (!e) return false;
        return (
          e.prefix !== r.prefix ||
          e.next_number !== r.next_number ||
          e.padding !== r.padding ||
          e.yearly_reset !== r.yearly_reset
        );
      })
      .map((r) => r.doc_type);
  }

  async load(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.admin.numberSeries();
      this.resetEdits();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  private resetEdits(): void {
    const edits: Record<string, SeriesEdit> = {};
    for (const r of this.rows) {
      edits[r.doc_type] = {
        prefix: r.prefix,
        next_number: r.next_number,
        padding: r.padding,
        yearly_reset: r.yearly_reset,
      };
    }
    this.edits = edits;
  }

  edit(docType: string): SeriesEdit | undefined {
    return this.edits[docType];
  }

  setPrefix(docType: string, prefix: string): void {
    const e = this.edits[docType];
    if (e) e.prefix = prefix;
  }

  setNext(docType: string, value: number): void {
    const e = this.edits[docType];
    if (e) e.next_number = value;
  }

  setPadding(docType: string, value: number): void {
    const e = this.edits[docType];
    if (e) e.padding = value;
  }

  setYearlyReset(docType: string, value: boolean): void {
    const e = this.edits[docType];
    if (e) e.yearly_reset = value;
  }

  async saveAll(): Promise<number> {
    const types = this.dirtyTypes;
    if (types.length === 0) {
      this.error = t('cfg.noChanges');
      return 0;
    }
    this.saving = true;
    this.error = '';
    let saved = 0;
    try {
      for (const docType of types) {
        const e = this.edits[docType];
        if (!e) continue;
        const updated = await api.admin.updateNumberSeries({
          doc_type: docType,
          prefix: e.prefix,
          next_number: e.next_number,
          padding: e.padding,
          yearly_reset: e.yearly_reset,
        });
        const index = this.rows.findIndex((r) => r.doc_type === docType);
        if (index >= 0) this.rows[index] = updated;
        saved += 1;
      }
      this.resetEdits();
      return saved;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('series.saveFailed');
      return saved;
    } finally {
      this.saving = false;
    }
  }
}
