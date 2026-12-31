import { api } from '../../lib/api/client';
import type {
  Customer,
  FieldError,
  InvoiceDraft,
  InvoiceLine,
  InvoiceTotals,
  Item,
  Mechanic,
  PrintKind,
  PrintPreviewResult,
  SalesInvoice,
  Warning,
} from '../../lib/api/types';
import { isApiError } from '../../lib/api/transport';
import { t } from '../../lib/i18n';

export interface LineMeta {
  on_hand?: number;
  bin?: string;
  last_cost?: number;
  margin_bp?: number;
  unit_allows_decimals?: boolean;
}

export interface ApprovalNeeded {
  action: string;
  line_no: number;
  item: string;
  price: number;
  floor: number;
}

/** The permission a supervisor approves for each approvable posting error (F06-FR-004, F06-FR-007, F05-FR-003). */
const APPROVAL_ACTIONS: Record<string, string> = {
  PRICE_BELOW_COST: 'sales.invoice.price_below_cost',
  DISCOUNT_ABOVE_MAX: 'sales.invoice.discount_above_max',
  NEGATIVE_STOCK_BLOCKED: 'stock.adjust.approve',
};

export type PostResult =
  | { ok: true; invoice: SalesInvoice }
  | { ok: false; reason: 'warnings' | 'errors' | 'approval' | 'error' };

function newUuid(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `req-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

function clone<T>(value: T): T {
  // `saved` is the tab's $state proxy, and structuredClone cannot clone proxies.
  // Drafts are JSON-safe (numbers, strings, arrays), so round-trip them instead.
  return JSON.parse(JSON.stringify(value)) as T;
}

/** Invoice screen state. The serialisable part lives in the tab so drafts survive a tab switch or reload. */
export class InvoiceState {
  draft = $state<InvoiceDraft | null>(null);
  totals = $state.raw<InvoiceTotals | null>(null);
  warnings = $state.raw<Warning[]>([]);
  errors = $state.raw<FieldError[]>([]);
  meta = $state<Record<number, LineMeta>>({});
  customer = $state.raw<Customer | null>(null);
  mechanic = $state.raw<Mechanic | null>(null);
  loading = $state(true);
  busy = $state(false);
  error = $state('');
  focusedLine = $state(0);
  approval = $state.raw<ApprovalNeeded | null>(null);
  posted = $state.raw<SalesInvoice | null>(null);
  acknowledged = $state<string[]>([]);
  lastPrintKind = $state<PrintKind>('DOT_MATRIX');

  /** Key of the draft's create (`sales_invoice_new_draft`). */
  private requestId: string;
  /**
   * Key of the post (`sales_invoice_post`). The backend keys idempotency by command, so the post
   * cannot reuse the draft's key: that would be refused as "already used for another request".
   * Kept across retries of the same post, so a repeated post returns the first result.
   */
  private postRequestId: string | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;
  private validateSeq = 0;
  /** The check now running; the next one waits for it, and only the newest waiting one is sent. */
  private checking: Promise<void> = Promise.resolve();
  /** The payment dialog is open: only then are the payments part of a check. */
  private paying = false;

  constructor(
    private readonly saved: Record<string, unknown>,
    private readonly onChange: () => void,
  ) {
    this.requestId = this.readString('client_request_id') ?? newUuid();
    this.saved.client_request_id = this.requestId;
    const savedDraft = this.saved.draft;
    if (savedDraft && typeof savedDraft === 'object') {
      this.draft = clone(savedDraft as InvoiceDraft);
      this.customer = (this.saved.customer as Customer | null | undefined) ?? null;
      this.mechanic = (this.saved.mechanic as Mechanic | null | undefined) ?? null;
      this.meta = (this.saved.meta as Record<number, LineMeta> | undefined) ?? {};
      this.acknowledged = (this.saved.acknowledged as string[] | undefined) ?? [];
    }
  }

  private readString(key: string): string | null {
    const v = this.saved[key];
    return typeof v === 'string' ? v : null;
  }

  get canSeeCost(): boolean {
    return this.permissions().includes('items.view_cost');
  }

  private permissions(): string[] {
    return typeof this.saved.permissions === 'object' && Array.isArray(this.saved.permissions)
      ? (this.saved.permissions as string[])
      : [];
  }

  hydratePermissions(permissions: readonly string[]): void {
    this.saved.permissions = [...permissions];
  }

  get isDirty(): boolean {
    return this.draft !== null && (this.draft.lines.length > 0 || this.draft.notes !== '');
  }

  /** Warnings the cashier has not accepted yet. The server refuses the post while there are any. */
  get pendingWarnings(): Warning[] {
    return this.warnings.filter((w) => !this.acknowledged.includes(w.key));
  }

  /** The item code of a line, for a warning that names the item by its id. */
  itemCode(itemId: number): string | undefined {
    return this.draft?.lines.find((l) => l.item_id === itemId)?.item_code;
  }

  private persist(): void {
    if (this.draft && !this.posted) {
      this.saved.draft = $state.snapshot(this.draft);
      this.saved.customer = this.customer ? $state.snapshot(this.customer) : null;
      this.saved.mechanic = this.mechanic ? $state.snapshot(this.mechanic) : null;
      this.saved.meta = $state.snapshot(this.meta);
      this.saved.acknowledged = [...this.acknowledged];
    }
    this.onChange();
  }

  async init(): Promise<void> {
    if (this.draft) {
      if (this.draft.customer_id !== null && !this.customer) {
        try {
          this.customer = await api.customers.get(this.draft.customer_id);
        } catch {
          this.customer = null;
        }
      }
      await this.refreshMeta();
      await this.validate();
      // The app may have closed with the payment dialog open.
      if (!this.paying && this.dropUnusedTenders()) this.persist();
      this.loading = false;
      return;
    }
    this.loading = true;
    try {
      this.draft = await api.sales.newDraft({ client_request_id: this.requestId });
      this.persist();
      await this.validate();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  private async refreshMeta(): Promise<void> {
    const ids = [...new Set((this.draft?.lines ?? []).map((l) => l.item_id))];
    await Promise.all(
      ids.map(async (id) => {
        try {
          const item = await api.items.get(id);
          const hits = await api.items.search({ query: item.code, limit: 5 });
          const hit = hits.find((h) => h.id === id);
          this.meta[id] = {
            on_hand: hit?.on_hand ?? this.meta[id]?.on_hand,
            bin: hit?.bin_location ?? item.bin_location,
            last_cost: item.last_cost,
            margin_bp: item.margin_bp,
            unit_allows_decimals: item.unit_allows_decimals,
          };
        } catch {
          // A missing item is reported by validate.
        }
      }),
    );
  }

  async setCustomer(customer: Customer | null): Promise<void> {
    if (!this.draft) return;
    this.customer = customer;
    if (customer) {
      this.draft.customer_id = customer.id;
      this.draft.customer_name = customer.name;
      this.draft.customer_phone = customer.mobile || customer.phone;
    } else {
      this.draft.customer_id = null;
      this.draft.customer_name = 'Walk-in';
      this.draft.customer_phone = '';
    }
    this.persist();
    await this.validate();
  }

  async setMechanic(mechanic: Mechanic | null): Promise<void> {
    if (!this.draft) return;
    this.mechanic = mechanic;
    this.draft.mechanic_id = mechanic?.id ?? null;
    this.persist();
  }

  async setVehicle(vehicle: string): Promise<void> {
    if (!this.draft) return;
    this.draft.vehicle_no = vehicle;
    this.persist();
  }

  async setNotes(notes: string): Promise<void> {
    if (!this.draft) return;
    this.draft.notes = notes;
    this.persist();
  }

  async addItem(item: Item, onHand?: number): Promise<number> {
    if (!this.draft) return -1;
    const line: InvoiceLine = {
      line_no: this.draft.lines.length + 1,
      item_id: item.id,
      item_code: item.code,
      description: item.description,
      qty: 1000,
      unit: item.unit,
      unit_price: item.selling_price,
      discount_bp: 0,
      discount_amount: 0,
      net_unit_price: item.selling_price,
      amount: item.selling_price,
      cost_amount: item.is_stock ? item.last_cost : 0,
    };
    this.meta[item.id] = {
      on_hand: onHand,
      bin: item.bin_location,
      last_cost: item.last_cost,
      margin_bp: item.margin_bp,
      unit_allows_decimals: item.unit_allows_decimals,
    };
    this.draft.lines.push(line);
    this.focusedLine = this.draft.lines.length - 1;
    this.persist();
    await this.validate();
    return this.focusedLine;
  }

  async removeLine(lineNo: number): Promise<void> {
    if (!this.draft) return;
    this.draft.lines = this.draft.lines.filter((l) => l.line_no !== lineNo);
    this.draft.lines.forEach((l, i) => (l.line_no = i + 1));
    this.focusedLine = Math.max(0, Math.min(this.focusedLine, this.draft.lines.length - 1));
    this.persist();
    await this.validate();
  }

  private line(lineNo: number): InvoiceLine | undefined {
    return this.draft?.lines.find((l) => l.line_no === lineNo);
  }

  async setQty(lineNo: number, qty: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.qty = qty;
    this.persist();
    this.schedule();
  }

  async setPrice(lineNo: number, price: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.unit_price = price;
    this.persist();
    this.schedule();
  }

  async setDiscount(lineNo: number, bp: number, amount: number): Promise<void> {
    const l = this.line(lineNo);
    if (!l) return;
    l.discount_bp = bp;
    l.discount_amount = amount;
    this.persist();
    this.schedule();
  }

  get due(): number {
    return this.totals?.net_total ?? 0;
  }

  private tenderedForRemaining(): number {
    if (!this.draft) return 0;
    return this.draft.tenders.reduce((a, t) => (t.kind === 'ON_ACCOUNT' ? a : a + t.amount), 0);
  }

  /** The payment dialog opened: cash for the amount due, or the payments typed before. */
  async openPayment(): Promise<void> {
    if (!this.draft) return;
    this.paying = true;
    const { tenders } = this.draft;
    if (tenders.length === 0) {
      tenders.push({ kind: 'CASH', amount: this.due });
    } else {
      // The amount on account is always the rest, and the invoice may have changed since.
      const onAccount = tenders.find((t) => t.kind === 'ON_ACCOUNT');
      if (onAccount) onAccount.amount = Math.max(0, this.due - this.tenderedForRemaining());
    }
    this.persist();
    await this.validate();
  }

  /** The payment dialog closed without a post: the cashier may change the invoice again. */
  async closePayment(): Promise<void> {
    this.paying = false;
    if (!this.draft || this.posted) return;
    this.dropUnusedTenders();
    this.persist();
    await this.validate();
  }

  /**
   * Drops payments with no amount, and cash for exactly the amount due: that is the pre-filled cash,
   * which must follow the total when payment opens again. Other typed payments stay.
   */
  private dropUnusedTenders(): boolean {
    if (!this.draft) return false;
    const before = this.draft.tenders.length;
    this.draft.tenders = this.draft.tenders.filter(
      (t) => t.amount !== 0 && !(t.kind === 'CASH' && t.amount === this.due),
    );
    return this.draft.tenders.length !== before;
  }

  async addTender(kind: 'CASH' | 'CHEQUE' | 'CARD' | 'ON_ACCOUNT'): Promise<void> {
    if (!this.draft) return;
    if (kind === 'ON_ACCOUNT') {
      // Opening the dialog pre-fills cash for the full amount. Choosing "On account"
      // must replace that cash prefill, not add a second tender for the same money.
      const onlyCashPrefill =
        this.draft.tenders.length === 1 &&
        this.draft.tenders[0]?.kind === 'CASH' &&
        this.draft.tenders[0]?.amount === this.due;
      if (onlyCashPrefill) this.draft.tenders = [];
      const remaining = Math.max(0, this.due - this.tenderedForRemaining());
      this.draft.tenders.push({ kind, amount: remaining });
    } else {
      this.draft.tenders.push({ kind, amount: 0 });
    }
    this.persist();
    await this.validate();
  }

  async updateTender(
    index: number,
    patch: Partial<InvoiceDraft['tenders'][number]>,
  ): Promise<void> {
    if (!this.draft) return;
    const t = this.draft.tenders[index];
    if (!t) return;
    Object.assign(t, patch);
    this.persist();
    await this.validate();
  }

  async removeTender(index: number): Promise<void> {
    if (!this.draft) return;
    this.draft.tenders.splice(index, 1);
    this.persist();
    await this.validate();
  }

  async setInvoiceDiscount(bp: number, amount: number): Promise<void> {
    if (!this.draft) return;
    this.draft.invoice_discount_bp = bp;
    this.draft.invoice_discount_amount = amount;
    this.persist();
    this.schedule();
  }

  private schedule(): void {
    // The draft has changed: an answer still on its way belongs to the draft before this edit.
    this.validateSeq += 1;
    this.cancelScheduled();
    this.timer = setTimeout(() => {
      this.timer = undefined;
      void this.validate();
    }, 120);
  }

  private cancelScheduled(): void {
    clearTimeout(this.timer);
    this.timer = undefined;
  }

  /**
   * Validate until the totals belong to the draft as it stands. A single `validate()` returns
   * without totals when a newer one (such as the delayed one after a quantity edit) overtakes it.
   */
  async settle(): Promise<void> {
    let seq: number;
    do {
      this.cancelScheduled();
      const run = this.validate();
      seq = this.validateSeq;
      await run;
    } while (seq !== this.validateSeq || this.timer !== undefined);
  }

  private snapshot(): InvoiceDraft | null {
    return this.draft ? (clone($state.snapshot(this.draft)) as InvoiceDraft) : null;
  }

  validate(): Promise<void> {
    const seq = ++this.validateSeq;
    this.checking = this.checking.then(() => this.check(seq));
    return this.checking;
  }

  private async check(seq: number): Promise<void> {
    if (seq !== this.validateSeq || this.posted) return;
    const draft = this.snapshot();
    if (!draft) return;
    // An unfinished payment is refused, which would leave the totals behind the lines.
    if (!this.paying) draft.tenders = [];
    this.error = '';
    try {
      const res = await api.sales.validate({ draft });
      if (seq !== this.validateSeq) return;
      this.totals = res.totals;
      this.warnings = res.warnings;
      // An invoice with no lines yet is not a mistake to report; posting it is still refused.
      this.errors =
        draft.lines.length === 0 ? res.errors.filter((e) => e.code !== 'NO_LINES') : res.errors;
      const byNo = new Map(res.lines.map((l) => [l.line_no, l]));
      if (this.draft) {
        for (const l of this.draft.lines) {
          const calc = byNo.get(l.line_no);
          if (calc) {
            l.discount_amount = calc.discount_amount;
            l.net_unit_price = calc.net_unit_price;
            l.amount = calc.amount;
            l.cost_amount = calc.cost_amount;
          }
        }
      }
    } catch (e) {
      if (seq === this.validateSeq && !this.posted) this.handleError(e);
    }
  }

  private handleError(e: unknown): void {
    if (!isApiError(e)) {
      this.error = t('common.loadFailed');
      return;
    }
    if (e.code === 'APPROVAL_REQUIRED') {
      const details = e.details ?? {};
      // The server names the refused rule and line in `errors`; it does not name the action.
      const refused = (details['errors'] as FieldError[] | undefined)?.[0];
      const lineNo = Number(details['line_no'] ?? refused?.line_no ?? 1);
      const line = this.line(lineNo);
      this.approval = {
        action: String(
          details['action'] ??
            APPROVAL_ACTIONS[refused?.code ?? ''] ??
            'sales.invoice.price_below_cost',
        ),
        line_no: lineNo,
        item: String(details['item'] ?? line?.item_code ?? ''),
        price: Number(details['price'] ?? line?.net_unit_price ?? 0),
        floor: Number(details['floor'] ?? 0),
      };
      this.error = '';
      return;
    }
    if (e.code === 'VALIDATION' && e.details) {
      const warnings = e.details['warnings'];
      const errors = e.details['errors'];
      if (Array.isArray(warnings)) this.warnings = warnings as Warning[];
      if (Array.isArray(errors)) this.errors = errors as FieldError[];
    }
    this.error = e.message;
  }

  applyApproval(token: string): void {
    if (!this.draft) return;
    for (const l of this.draft.lines) l.approval_token = token;
    this.approval = null;
    this.persist();
    void this.validate();
  }

  clearApproval(): void {
    this.approval = null;
  }

  acknowledge(): void {
    this.acknowledged = this.warnings.map((w) => w.key);
    this.persist();
  }

  async post(): Promise<PostResult> {
    const draft = this.snapshot();
    if (!draft) return { ok: false, reason: 'error' };
    this.cancelScheduled();
    this.busy = true;
    this.errors = [];
    try {
      this.postRequestId ??= newUuid();
      const approvalToken = draft.lines.find((l) => l.approval_token)?.approval_token;
      const invoice = await api.sales.post({
        draft,
        acknowledged_warnings: [...this.acknowledged],
        client_request_id: this.postRequestId,
        ...(approvalToken ? { approval_token: approvalToken } : {}),
      });
      this.posted = invoice;
      // The draft is an invoice now: a tab restored after a restart must start a new one.
      delete this.saved.draft;
      delete this.saved.client_request_id;
      this.onChange();
      this.errors = [];
      this.warnings = [];
      return { ok: true, invoice };
    } catch (e) {
      if (isApiError(e) && e.code === 'APPROVAL_REQUIRED') {
        this.handleError(e);
        return { ok: false, reason: 'approval' };
      }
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

  async print(kind: PrintKind): Promise<PrintPreviewResult | null> {
    if (!this.posted) return null;
    this.lastPrintKind = kind;
    try {
      return await api.sales.print({ invoice_id: this.posted.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async preview(kind: PrintKind): Promise<PrintPreviewResult | null> {
    if (!this.posted) return null;
    this.lastPrintKind = kind;
    try {
      return await api.sales.preview({ doc_type: 'SALES_INVOICE', doc_id: this.posted.id, kind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async reprintLast(): Promise<PrintPreviewResult | null> {
    try {
      const list = await api.sales.search({});
      const last = list[0];
      if (!last) return null;
      this.posted = last;
      return await api.sales.print({ invoice_id: last.id, kind: this.lastPrintKind });
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }

  async park(): Promise<boolean> {
    const draft = this.snapshot();
    if (!draft) return false;
    this.cancelScheduled();
    this.busy = true;
    try {
      await api.sales.saveDraft({ draft });
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return false;
    } finally {
      this.busy = false;
    }
  }
}
