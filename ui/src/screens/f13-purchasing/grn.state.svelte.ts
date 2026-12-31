import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  FieldError,
  Grn,
  GrnDraft,
  GrnExtraCost,
  GrnLine,
  GrnTotals,
  Item,
  PrintKind,
  PrintPreviewResult,
  Supplier,
  Warning,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';

export interface GrnLineMeta {
  unit_allows_decimals: boolean;
  on_hand?: number;
}

export type GrnPostResult =
  { ok: true; grn: Grn } | { ok: false; reason: 'warnings' | 'errors' | 'error' };

function newUuid(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `grn-req-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

function clone<T>(value: T): T {
  // `saved` is the tab's $state proxy; structuredClone cannot clone proxies.
  return JSON.parse(JSON.stringify(value)) as T;
}

/** GRN entry/view state (S23/S24, F13). Serialisable state lives in the tab so drafts survive. */
export class GrnState {
  draft = $state<GrnDraft | null>(null);
  totals = $state.raw<GrnTotals | null>(null);
  warnings = $state.raw<Warning[]>([]);
  errors = $state.raw<FieldError[]>([]);
  meta = $state<Record<number, GrnLineMeta>>({});
  supplier = $state.raw<Supplier | null>(null);
  loading = $state(true);
  busy = $state(false);
  error = $state('');
  readOnly = $state(false);
  posted = $state.raw<Grn | null>(null);
  acknowledged = $state<string[]>([]);
  /** Validation messages stay hidden until a field is touched or Post is attempted. */
  validationStarted = $state(false);

  private requestId: string;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private validateSeq = 0;
  private readonly loadId: number | null;

  constructor(
    private readonly saved: Record<string, unknown>,
    params: Record<string, unknown>,
    private readonly onChange: () => void,
  ) {
    this.requestId = this.readString('client_request_id') ?? newUuid();
    this.saved.client_request_id = this.requestId;
    this.loadId = typeof params.id === 'number' ? params.id : null;
    const draft = params.draft;
    if (draft && typeof draft === 'object') {
      this.draft = clone(draft as GrnDraft);
      this.saved.draft = clone(this.draft);
    } else if (this.saved.draft && typeof this.saved.draft === 'object') {
      this.draft = clone(this.saved.draft as GrnDraft);
    }
    const meta = this.saved.meta;
    if (meta && typeof meta === 'object') {
      this.meta = meta as Record<number, GrnLineMeta>;
    }
    const ack = this.saved.acknowledged;
    if (Array.isArray(ack)) this.acknowledged = ack as string[];
  }

  private readString(key: string): string | null {
    const v = this.saved[key];
    return typeof v === 'string' ? v : null;
  }

  get isDirty(): boolean {
    return !this.readOnly && this.draft !== null && this.draft.lines.length > 0;
  }

  get canPost(): boolean {
    return !this.readOnly && this.draft !== null;
  }

  /** Errors shown in the banner: nothing on a fresh blank form (F13 draft friendliness). */
  get shownErrors(): FieldError[] {
    return this.validationStarted ? this.errors : [];
  }

  private persist(): void {
    if (this.draft) {
      this.saved.draft = $state.snapshot(this.draft);
      this.saved.meta = $state.snapshot(this.meta);
      this.saved.acknowledged = [...this.acknowledged];
    }
    this.onChange();
  }

  async init(): Promise<void> {
    this.loading = true;
    try {
      if (this.loadId !== null) {
        await this.loadPosted(this.loadId);
        return;
      }
      if (this.draft) {
        // Resuming a saved draft: showing its validation messages is helpful, not surprising.
        this.validationStarted = true;
        await this.hydrateSupplier();
        await this.refreshMeta();
        await this.validate();
        return;
      }
      this.draft = await api.grn.newDraft({ client_request_id: this.requestId });
      this.persist();
      await this.validate();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  async loadPosted(id: number): Promise<void> {
    const grn = await api.grn.get({ id });
    this.posted = grn;
    this.readOnly = true;
    this.draft = {
      draft_id: `grn-${grn.id}`,
      business_date: grn.business_date,
      supplier_id: grn.supplier_id,
      supplier_name: grn.supplier_name,
      supplier_invoice_no: grn.supplier_invoice_no,
      supplier_invoice_date: grn.supplier_invoice_date,
      supplier_invoice_total: grn.supplier_invoice_total,
      payment_type: grn.payment_type,
      extra_costs: grn.extra_costs,
      lines: grn.lines,
      notes: grn.notes,
    };
    this.totals = grn.totals;
    this.supplier = await api.suppliers.get(grn.supplier_id).catch(() => null);
    this.loading = false;
  }

  private async hydrateSupplier(): Promise<void> {
    if (!this.draft || this.draft.supplier_id === null) {
      this.supplier = null;
      return;
    }
    try {
      this.supplier = await api.suppliers.get(this.draft.supplier_id);
    } catch {
      this.supplier = null;
    }
  }

  private async refreshMeta(): Promise<void> {
    const ids = [...new Set((this.draft?.lines ?? []).map((l) => l.item_id))];
    await Promise.all(
      ids.map(async (id) => {
        try {
          const item = await api.items.get(id);
          this.meta[id] = {
            unit_allows_decimals: item.unit_allows_decimals,
            on_hand: this.meta[id]?.on_hand,
          };
        } catch {
          // Missing items are reported by validate.
        }
      }),
    );
  }

  async setSupplier(supplier: Supplier | null): Promise<void> {
    if (!this.draft) return;
    this.validationStarted = true;
    this.supplier = supplier;
    this.draft.supplier_id = supplier?.id ?? null;
    this.draft.supplier_name = supplier?.name ?? '';
    this.persist();
    await this.validate();
  }

  async setField(patch: Partial<GrnDraft>): Promise<void> {
    if (!this.draft) return;
    this.validationStarted = true;
    Object.assign(this.draft, patch);
    this.persist();
    this.schedule();
  }

  async setInvoiceTotal(total: number | null): Promise<void> {
    await this.setField({ supplier_invoice_total: total && total > 0 ? total : null });
  }

  async addItem(item: Item, onHand?: number): Promise<number> {
    if (!this.draft || this.readOnly) return -1;
    this.validationStarted = true;
    const qty = 1000;
    const previous = this.draft.lines[this.draft.lines.length - 1];
    const line: GrnLine = {
      line_no: this.draft.lines.length + 1,
      item_id: item.id,
      item_code: item.code,
      description: item.description,
      unit: item.unit,
      qty,
      supplier_price: item.last_cost,
      discount_bp: previous?.discount_bp ?? item.last_supplier_discount_bp,
      unit_cost: 0,
      landed_unit_cost: 0,
      margin_bp: previous?.margin_bp ?? item.margin_bp,
      selling_price: item.selling_price,
      previous_selling_price: item.selling_price,
      update_price: false,
      value: 0,
      label_qty: qty,
    };
    this.meta[item.id] = { unit_allows_decimals: item.unit_allows_decimals, on_hand: onHand };
    this.draft.lines.push(line);
    this.persist();
    await this.validate();
    return this.draft.lines.length - 1;
  }

  async removeLine(lineNo: number): Promise<void> {
    if (!this.draft) return;
    this.validationStarted = true;
    this.draft.lines = this.draft.lines.filter((l) => l.line_no !== lineNo);
    this.draft.lines.forEach((l, i) => (l.line_no = i + 1));
    this.persist();
    await this.validate();
  }

  private line(lineNo: number): GrnLine | undefined {
    return this.draft?.lines.find((l) => l.line_no === lineNo);
  }

  async setQty(lineNo: number, qty: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.qty = qty;
    l.label_qty = qty;
    this.persist();
    this.schedule();
  }

  async setPrice(lineNo: number, price: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.supplier_price = price;
    this.persist();
    this.schedule();
  }

  async setDiscount(lineNo: number, bp: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.discount_bp = bp;
    this.persist();
    this.schedule();
  }

  async setMargin(lineNo: number, bp: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.margin_bp = bp;
    this.persist();
    this.schedule();
  }

  async setExtraCosts(costs: GrnExtraCost[]): Promise<void> {
    if (!this.draft) return;
    this.validationStarted = true;
    this.draft.extra_costs = costs.map((c) => ({ ...c }));
    this.persist();
    await this.validate();
  }

  private schedule(): void {
    this.validationStarted = true;
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.validate(), 120);
  }

  private snapshot(): GrnDraft | null {
    return this.draft ? (clone($state.snapshot(this.draft)) as GrnDraft) : null;
  }

  async validate(): Promise<void> {
    const draft = this.snapshot();
    if (!draft) return;
    const seq = ++this.validateSeq;
    this.error = '';
    try {
      const res = await api.grn.validate({ draft });
      if (seq !== this.validateSeq) return;
      this.totals = res.totals;
      this.warnings = res.warnings;
      this.errors = res.errors;
      const byNo = new Map(res.lines.map((l) => [l.line_no, l]));
      if (this.draft) {
        for (const l of this.draft.lines) {
          const calc = byNo.get(l.line_no);
          if (calc) {
            l.unit_cost = calc.unit_cost;
            l.landed_unit_cost = calc.landed_unit_cost;
            l.selling_price = calc.selling_price;
            l.update_price = calc.update_price;
            l.value = calc.value;
          }
        }
      }
    } catch (e) {
      if (seq === this.validateSeq) this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  acknowledge(): void {
    this.acknowledged = this.warnings.map((w) => w.key);
    this.persist();
  }

  async post(): Promise<GrnPostResult> {
    const draft = this.snapshot();
    if (!draft) return { ok: false, reason: 'error' };
    this.validationStarted = true;
    this.busy = true;
    this.errors = [];
    try {
      const grn = await api.grn.post({
        draft,
        acknowledged_warnings: [...this.acknowledged],
        client_request_id: this.requestId,
      });
      this.posted = grn;
      this.warnings = [];
      this.errors = [];
      this.readOnly = true;
      return { ok: true, grn };
    } catch (e) {
      if (isApiError(e) && e.code === 'VALIDATION' && e.details?.['warnings']) {
        this.warnings = e.details['warnings'] as Warning[];
        return { ok: false, reason: 'warnings' };
      }
      if (isApiError(e) && e.code === 'VALIDATION' && e.details?.['errors']) {
        this.errors = e.details['errors'] as FieldError[];
        this.error = e.message;
        return { ok: false, reason: 'errors' };
      }
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return { ok: false, reason: 'error' };
    } finally {
      this.busy = false;
    }
  }

  async park(): Promise<boolean> {
    const draft = this.snapshot();
    if (!draft) return false;
    this.busy = true;
    try {
      await api.grn.saveDraft({ draft });
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** The posted GRN on screen: nothing is printed or counted (F13-FR-011 offers the print). */
  async preview(kind: PrintKind = 'DOT_MATRIX'): Promise<PrintPreviewResult | null> {
    if (!this.posted) return null;
    try {
      return await api.sales.preview({ doc_type: 'GRN', doc_id: this.posted.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async print(kind: PrintKind = 'DOT_MATRIX'): Promise<PrintPreviewResult | null> {
    if (!this.posted) return null;
    try {
      return await api.grn.print({ grn_id: this.posted.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }
}
