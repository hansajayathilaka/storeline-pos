// The stock adjustment screen's state (F05-FR-030/031): one adjustment at a time. A draft holds signed
// quantities (a minus takes stock out); posting moves stock. The backend decides the warnings and the
// approvals a post needs; this state only carries the user's acknowledgements and the approval token.
import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  AdjustmentLineInput,
  AdjustmentReason,
  Cents,
  Item,
  Milli,
  StockAdjustment,
  Warning,
  Ymd,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

/** A line the user is editing: the saved line's data, or a picked item not yet saved. */
export interface AdjustmentDraftLine {
  key: number;
  item_id: number;
  code: string;
  description: string;
  unit: string;
  qty: Milli;
  unit_cost: Cents | null;
  note: string;
}

export interface AdjustmentSetup {
  reason: AdjustmentReason;
  businessDate: Ymd;
  note: string;
}

export type PostOutcome =
  | { status: 'posted' }
  | { status: 'warnings'; warnings: Warning[] }
  | { status: 'approval' }
  | { status: 'failed'; message: string };

export function defaultAdjustmentSetup(businessDate: Ymd): AdjustmentSetup {
  return { reason: 'DAMAGED', businessDate, note: '' };
}

function newUuid(): string {
  return globalThis.crypto.randomUUID();
}

export class AdjustmentState {
  setup = $state<AdjustmentSetup>(defaultAdjustmentSetup(''));
  adjustment = $state.raw<StockAdjustment | null>(null);
  lines = $state.raw<AdjustmentDraftLine[]>([]);
  /** Warning keys the user confirmed for this post. */
  acknowledged = $state.raw<string[]>([]);
  warnings = $state.raw<Warning[]>([]);
  approvalToken = $state<string | undefined>(undefined);
  requestId = $state('');
  postRequestId = $state('');
  dirty = $state(false);
  busy = $state(false);
  error = $state('');
  private nextKey = 1;

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
  ) {
    const stored = saved.setup;
    this.setup =
      stored && typeof stored === 'object'
        ? { ...defaultAdjustmentSetup(businessDate), ...(stored as Partial<AdjustmentSetup>) }
        : defaultAdjustmentSetup(businessDate);
    this.adjustment = (saved.adjustment as StockAdjustment | null | undefined) ?? null;
    this.lines = ((saved.lines as AdjustmentDraftLine[] | undefined) ?? []).map((l) => ({ ...l }));
    this.nextKey = this.lines.reduce((m, l) => Math.max(m, l.key + 1), 1);
    this.requestId = typeof saved.requestId === 'string' ? saved.requestId : newUuid();
    this.postRequestId = typeof saved.postRequestId === 'string' ? saved.postRequestId : newUuid();
    this.dirty = saved.dirty === true;
  }

  private persist(): void {
    this.saved.setup = $state.snapshot(this.setup);
    this.saved.adjustment = this.adjustment ? $state.snapshot(this.adjustment) : null;
    this.saved.lines = $state.snapshot(this.lines);
    this.saved.requestId = this.requestId;
    this.saved.postRequestId = this.postRequestId;
    this.saved.dirty = this.dirty;
  }

  get isDraft(): boolean {
    return this.adjustment === null || this.adjustment.status === 'DRAFT';
  }

  /** Adds a picked item with one unit (the default) for the user to correct. */
  pick(item: Item): void {
    if (!this.isDraft) return;
    this.lines = [
      ...this.lines,
      {
        key: this.nextKey++,
        item_id: item.id,
        code: item.code,
        description: item.description,
        unit: item.unit,
        qty: 1000,
        unit_cost: null,
        note: '',
      },
    ];
    this.touch();
  }

  setQty(key: number, qty: Milli): void {
    this.patch(key, { qty });
  }

  setCost(key: number, cost: Cents | null): void {
    this.patch(key, { unit_cost: cost });
  }

  setNote(key: number, note: string): void {
    this.patch(key, { note });
  }

  remove(key: number): void {
    this.lines = this.lines.filter((l) => l.key !== key);
    this.touch();
  }

  private patch(key: number, change: Partial<AdjustmentDraftLine>): void {
    this.lines = this.lines.map((l) => (l.key === key ? { ...l, ...change } : l));
    this.touch();
  }

  /** Any edit (a line or a header field) makes the draft dirty and clears the last post's warnings. */
  touch(): void {
    this.dirty = true;
    this.acknowledged = [];
    this.warnings = [];
    this.persist();
  }

  private inputs(): AdjustmentLineInput[] {
    return this.lines.map((l) => ({
      item_id: l.item_id,
      qty: l.qty,
      ...(l.unit_cost !== null ? { unit_cost: l.unit_cost } : {}),
      ...(l.note.trim() ? { note: l.note.trim() } : {}),
    }));
  }

  /** Creates the draft on the first save, then updates it. A posted adjustment is not saved. */
  async save(): Promise<boolean> {
    if (!this.isDraft) return false;
    if (this.lines.length === 0) {
      this.error = t('adjustment.noLines');
      return false;
    }
    if (this.lines.some((l) => l.qty === 0)) {
      this.error = t('adjustment.zeroQty');
      return false;
    }
    this.busy = true;
    this.error = '';
    try {
      const note = this.setup.note.trim();
      const adjustment = this.adjustment
        ? await api.stockAdjustments.update({
            adjustment_id: this.adjustment.id,
            row_version: this.adjustment.row_version,
            reason: this.setup.reason,
            ...(note ? { note } : {}),
            lines: this.inputs(),
          })
        : await api.stockAdjustments.create({
            client_request_id: this.requestId,
            reason: this.setup.reason,
            business_date: this.setup.businessDate,
            ...(note ? { note } : {}),
            lines: this.inputs(),
          });
      this.adopt(adjustment);
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('adjustment.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Makes a saved adjustment the screen's: its lines replace the draft lines. */
  private adopt(adjustment: StockAdjustment): void {
    this.adjustment = adjustment;
    this.setup = {
      ...this.setup,
      reason: adjustment.reason,
      businessDate: adjustment.business_date,
      note: adjustment.note,
    };
    this.lines = adjustment.lines.map((l, i) => ({
      key: i + 1,
      item_id: l.item_id,
      code: l.code,
      description: l.description,
      unit: l.unit,
      qty: l.qty,
      unit_cost: l.unit_cost,
      note: l.note,
    }));
    this.nextKey = this.lines.length + 1;
    this.dirty = false;
    this.persist();
  }

  async open(id: number): Promise<boolean> {
    this.busy = true;
    this.error = '';
    try {
      this.acknowledged = [];
      this.warnings = [];
      this.approvalToken = undefined;
      this.requestId = newUuid();
      this.postRequestId = newUuid();
      this.adopt(await api.stockAdjustments.get({ adjustment_id: id }));
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('adjustment.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Starts a new adjustment (nothing is sent until the first save). */
  newAdjustment(): void {
    this.adjustment = null;
    this.lines = [];
    this.nextKey = 1;
    this.setup = { ...this.setup, note: '' };
    this.requestId = newUuid();
    this.postRequestId = newUuid();
    this.acknowledged = [];
    this.warnings = [];
    this.approvalToken = undefined;
    this.dirty = false;
    this.error = '';
    this.persist();
  }

  /**
   * Posts the adjustment. A draft with unsaved edits is saved first. The backend answers a post that
   * needs a warning acknowledged or a supervisor approval with an error; those are returned as outcomes,
   * so the screen can ask and post again with the acknowledgement or token.
   */
  async post(): Promise<PostOutcome> {
    if (this.dirty || this.adjustment === null) {
      if (!(await this.save())) return { status: 'failed', message: this.error };
    }
    const adjustment = this.adjustment;
    if (!adjustment) return { status: 'failed', message: t('adjustment.failed') };
    this.busy = true;
    this.error = '';
    try {
      const res = await api.stockAdjustments.post({
        client_request_id: this.postRequestId,
        adjustment_id: adjustment.id,
        acknowledged_warnings: this.acknowledged,
        ...(this.approvalToken ? { approval_token: this.approvalToken } : {}),
      });
      this.warnings = res.warnings;
      this.adopt(res.adjustment);
      this.approvalToken = undefined;
      return { status: 'posted' };
    } catch (e) {
      if (isApiError(e) && e.code === 'APPROVAL_REQUIRED') return { status: 'approval' };
      if (isApiError(e) && e.code === 'VALIDATION' && Array.isArray(e.details?.['warnings'])) {
        this.warnings = e.details['warnings'] as Warning[];
        return { status: 'warnings', warnings: this.warnings };
      }
      const message = isApiError(e) ? e.message : t('adjustment.failed');
      this.error = message;
      return { status: 'failed', message };
    } finally {
      this.busy = false;
    }
  }

  /** The user confirmed the shown warnings: their keys go with the next post. */
  acknowledgeWarnings(): void {
    this.acknowledged = this.warnings.map((w) => w.key);
  }

  setApproval(token: string): void {
    this.approvalToken = token;
  }

  get canPostNow(): boolean {
    return this.adjustment !== null && this.adjustment.status === 'DRAFT' && !this.busy;
  }
}
