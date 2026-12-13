import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  Customer,
  FieldError,
  InvoiceDraft,
  InvoiceLine,
  Item,
  Quotation,
  QuotationDraft,
  QuotationStatus,
  QuotationTotals,
  Ymd,
} from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';

export type QuotationStatusFilter = 'ALL' | QuotationStatus;
export type QuotationMode = 'list' | 'edit' | 'view';

export interface QuotationFilters {
  query: string;
  status: QuotationStatusFilter;
  from: Ymd;
  to: Ymd;
  min_amount: number;
  max_amount: number;
}

export interface QuoteLineMeta {
  on_hand?: number;
  bin?: string;
  last_cost?: number;
  margin_bp?: number;
  unit_allows_decimals?: boolean;
}

export function defaultQuotationFilters(businessDate: Ymd): QuotationFilters {
  return {
    query: '',
    status: 'ALL',
    from: addDays(businessDate, -30),
    to: businessDate,
    min_amount: 0,
    max_amount: 0,
  };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class QuotationsState {
  filters = $state<QuotationFilters>(defaultQuotationFilters(''));
  rows = $state.raw<Quotation[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  mode = $state<QuotationMode>('list');
  draft = $state<QuotationDraft | null>(null);
  viewing = $state.raw<Quotation | null>(null);
  selectedId = $state<number | null>(null);
  customer = $state.raw<Customer | null>(null);
  totals = $state.raw<QuotationTotals | null>(null);
  errors = $state.raw<FieldError[]>([]);
  meta = $state.raw<Record<number, QuoteLineMeta>>({});
  busy = $state(false);

  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly saved: Record<string, unknown>,
    private readonly businessDate: Ymd,
  ) {
    const base = defaultQuotationFilters(businessDate);
    const stored = saved.filters;
    this.filters =
      stored && typeof stored === 'object'
        ? { ...base, ...(stored as Partial<QuotationFilters>) }
        : base;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
    if (saved.mode === 'edit' || saved.mode === 'view' || saved.mode === 'list') {
      this.mode = saved.mode;
    }
    if (saved.draft && typeof saved.draft === 'object') {
      this.draft = clone(saved.draft as QuotationDraft);
    }
    this.viewing = (saved.viewing as Quotation | null | undefined) ?? null;
    this.selectedId = typeof saved.selectedId === 'number' ? saved.selectedId : null;
    this.customer = (saved.customer as Customer | null | undefined) ?? null;
    this.meta = (saved.meta as Record<number, QuoteLineMeta> | undefined) ?? {};
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
    this.saved.mode = this.mode;
    this.saved.draft = this.draft ? $state.snapshot(this.draft) : null;
    this.saved.viewing = this.viewing ? $state.snapshot(this.viewing) : null;
    this.saved.selectedId = this.selectedId;
    this.saved.customer = this.customer ? $state.snapshot(this.customer) : null;
    this.saved.meta = $state.snapshot(this.meta);
  }

  private request() {
    const f = this.filters;
    return {
      query: f.query.trim() === '' ? undefined : f.query.trim(),
      status: f.status === 'ALL' ? undefined : f.status,
      from: f.from || undefined,
      to: f.to || undefined,
      min_amount: f.min_amount > 0 ? f.min_amount : undefined,
      max_amount: f.max_amount > 0 ? f.max_amount : undefined,
      limit: 100,
    };
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.quotations.list(this.request());
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      this.loading = false;
    }
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.persist();
  }

  backToList(): void {
    this.mode = 'list';
    this.draft = null;
    this.viewing = null;
    this.selectedId = null;
    this.errors = [];
    this.persist();
  }

  async newQuotation(): Promise<void> {
    this.error = '';
    try {
      this.draft = await api.quotations.newDraft();
      this.selectedId = null;
      this.viewing = null;
      this.customer = null;
      this.meta = {};
      this.totals = null;
      this.errors = [];
      this.mode = 'edit';
      this.persist();
      await this.validate();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async open(row: Quotation | undefined): Promise<void> {
    if (!row) return;
    try {
      const full = await api.quotations.get({ id: row.id });
      this.viewing = full;
      this.selectedId = full.id;
      this.mode = 'view';
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async edit(row: Quotation | undefined): Promise<void> {
    if (!row) return;
    try {
      const full = await api.quotations.get({ id: row.id });
      this.viewing = null;
      this.selectedId = full.id;
      this.draft = {
        kind: full.kind,
        business_date: full.business_date,
        valid_until: full.valid_until,
        customer_id: full.customer_id,
        customer_name: full.customer_name,
        customer_phone: full.customer_phone,
        mechanic_id: full.mechanic_id,
        lines: full.lines.map((l) => ({ ...l })),
        notes: full.notes,
      };
      this.customer =
        full.customer_id === null
          ? null
          : await api.customers.get(full.customer_id).catch(() => null);
      this.meta = {};
      this.mode = 'edit';
      await this.refreshMeta();
      await this.validate();
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async setCustomer(customer: Customer | null): Promise<void> {
    if (!this.draft) return;
    this.customer = customer;
    this.draft.customer_id = customer?.id ?? null;
    this.draft.customer_name = customer?.name ?? 'Walk-in';
    this.draft.customer_phone = customer?.mobile ?? customer?.phone ?? '';
    this.persist();
  }

  async setValidUntil(value: Ymd): Promise<void> {
    if (!this.draft) return;
    this.draft.valid_until = value;
    this.persist();
  }

  async setNotes(value: string): Promise<void> {
    if (!this.draft) return;
    this.draft.notes = value;
    this.persist();
  }

  async addItem(item: Item, onHand?: number): Promise<void> {
    if (!this.draft) return;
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
    };
    this.meta[item.id] = {
      on_hand: onHand,
      bin: item.bin_location,
      last_cost: item.last_cost,
      margin_bp: item.margin_bp,
      unit_allows_decimals: item.unit_allows_decimals,
    };
    this.draft.lines.push(line);
    this.persist();
    await this.validate();
  }

  async removeLine(lineNo: number): Promise<void> {
    if (!this.draft) return;
    this.draft.lines = this.draft.lines.filter((l) => l.line_no !== lineNo);
    this.draft.lines.forEach((l, i) => (l.line_no = i + 1));
    this.persist();
    await this.validate();
  }

  setQty(lineNo: number, qty: number): void {
    const line = this.draft?.lines.find((l) => l.line_no === lineNo);
    if (!line) return;
    line.qty = qty;
    this.persist();
    this.schedule();
  }

  setPrice(lineNo: number, price: number): void {
    const line = this.draft?.lines.find((l) => l.line_no === lineNo);
    if (!line) return;
    line.unit_price = price;
    this.persist();
    this.schedule();
  }

  setDiscount(lineNo: number, bp: number, amount: number): void {
    const line = this.draft?.lines.find((l) => l.line_no === lineNo);
    if (!line) return;
    line.discount_bp = bp;
    line.discount_amount = amount;
    this.persist();
    this.schedule();
  }

  private schedule(): void {
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.validate(), 120);
  }

  private async refreshMeta(): Promise<void> {
    const ids = [...new Set((this.draft?.lines ?? []).map((l) => l.item_id))];
    await Promise.all(
      ids.map(async (id) => {
        try {
          const item = await api.items.get(id);
          this.meta[id] = {
            last_cost: item.last_cost,
            margin_bp: item.margin_bp,
            bin: item.bin_location,
            unit_allows_decimals: item.unit_allows_decimals,
          };
        } catch {
          // validate reports missing items
        }
      }),
    );
  }

  async validate(): Promise<void> {
    const draft = this.draft ? clone($state.snapshot(this.draft)) : null;
    if (!draft) return;
    try {
      const res = await api.quotations.validate({ draft });
      this.totals = res.totals;
      this.errors = res.errors;
      const byNo = new Map(res.lines.map((l) => [l.line_no, l]));
      if (this.draft) {
        for (const line of this.draft.lines) {
          const calc = byNo.get(line.line_no);
          if (calc) {
            line.discount_amount = calc.discount_amount;
            line.net_unit_price = calc.net_unit_price;
            line.amount = calc.amount;
          }
        }
      }
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  async save(): Promise<boolean> {
    if (!this.draft) return false;
    const draft = clone($state.snapshot(this.draft));
    this.busy = true;
    this.error = '';
    try {
      const saved = await api.quotations.save({
        draft,
        ...(this.selectedId !== null ? { quotation_id: this.selectedId } : {}),
      });
      this.viewing = saved;
      this.selectedId = saved.id;
      this.draft = null;
      this.mode = 'view';
      await this.run();
      this.persist();
      return true;
    } catch (e) {
      if (isApiError(e) && Array.isArray(e.details?.['errors'])) {
        this.errors = e.details['errors'] as FieldError[];
      }
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  async convert(): Promise<InvoiceDraft | null> {
    if (this.selectedId === null) return null;
    try {
      const res = await api.quotations.convert({ id: this.selectedId });
      this.viewing = res.quotation;
      await this.run();
      return res.draft;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    }
  }
}
