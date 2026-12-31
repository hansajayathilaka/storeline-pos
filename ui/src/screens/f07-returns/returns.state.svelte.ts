import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  FieldError,
  RefundMethod,
  ReturnCondition,
  ReturnReason,
  SalesReturn,
  SalesReturnDraft,
  SalesReturnValidateResult,
  Ymd,
} from '../../lib/api/types';
import { addDays } from '../../lib/format';
import { t } from '../../lib/i18n';
import { RequestIds } from '../../lib/util/requestId';

export type ReturnMode = 'list' | 'edit' | 'view';

export interface ReturnFilters {
  query: string;
  from: Ymd;
  to: Ymd;
}

export function defaultReturnFilters(businessDate: Ymd): ReturnFilters {
  return { query: '', from: addDays(businessDate, -30), to: businessDate };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class ReturnsState {
  filters = $state<ReturnFilters>(defaultReturnFilters(''));
  rows = $state.raw<SalesReturn[]>([]);
  loading = $state(false);
  error = $state('');
  cursor = $state(0);

  mode = $state<ReturnMode>('list');
  draft = $state<SalesReturnDraft | null>(null);
  viewing = $state.raw<SalesReturn | null>(null);
  totals = $state.raw<SalesReturnValidateResult | null>(null);
  errors = $state.raw<FieldError[]>([]);
  busy = $state(false);

  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly saved: Record<string, unknown>,
    private readonly businessDate: Ymd,
  ) {
    const base = defaultReturnFilters(businessDate);
    this.filters =
      saved.filters && typeof saved.filters === 'object'
        ? { ...base, ...(saved.filters as Partial<ReturnFilters>) }
        : base;
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
    if (saved.mode === 'edit' || saved.mode === 'view' || saved.mode === 'list') {
      this.mode = saved.mode;
    }
    if (saved.draft && typeof saved.draft === 'object') {
      this.draft = clone(saved.draft as SalesReturnDraft);
    }
    this.viewing = (saved.viewing as SalesReturn | null | undefined) ?? null;
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
    this.saved.mode = this.mode;
    this.saved.draft = this.draft ? $state.snapshot(this.draft) : null;
    this.saved.viewing = this.viewing ? $state.snapshot(this.viewing) : null;
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      this.rows = await api.returns.list({
        query: this.filters.query.trim() || undefined,
        from: this.filters.from || undefined,
        to: this.filters.to || undefined,
        limit: 100,
      });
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
    this.errors = [];
    this.persist();
  }

  async start(invoiceId: number): Promise<boolean> {
    this.error = '';
    try {
      this.draft = await api.returns.fromInvoice({ invoice_id: invoiceId });
      this.viewing = null;
      this.mode = 'edit';
      this.totals = null;
      this.errors = [];
      this.persist();
      await this.validate();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return false;
    }
  }

  open(row: SalesReturn | undefined): void {
    if (!row) return;
    this.viewing = row;
    this.mode = 'view';
    this.persist();
  }

  setReason(reason: ReturnReason): void {
    if (!this.draft) return;
    this.draft.reason = reason;
    this.persist();
  }

  setNote(note: string): void {
    if (!this.draft) return;
    this.draft.note = note;
    this.persist();
  }

  setRefund(method: RefundMethod): void {
    if (!this.draft) return;
    this.draft.refund_method = method;
    this.persist();
    void this.validate();
  }

  setCondition(lineNo: number, condition: ReturnCondition): void {
    const line = this.draft?.lines.find((l) => l.line_no === lineNo);
    if (!line) return;
    line.condition = condition;
    this.persist();
  }

  setQty(lineNo: number, qty: number): void {
    const line = this.draft?.lines.find((l) => l.line_no === lineNo);
    if (!line) return;
    line.return_qty = qty;
    this.persist();
    clearTimeout(this.timer);
    this.timer = setTimeout(() => void this.validate(), 120);
  }

  async validate(): Promise<void> {
    const draft = this.draft ? clone($state.snapshot(this.draft)) : null;
    if (!draft) return;
    try {
      this.totals = await api.returns.validate({ draft });
      this.errors = this.totals.errors;
      const byNo = new Map(this.totals.lines.map((l) => [l.line_no, l]));
      if (this.draft) {
        for (const line of this.draft.lines) {
          const calc = byNo.get(line.line_no);
          if (calc) line.amount = calc.amount;
        }
      }
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  private readonly ids = new RequestIds();

  async post(): Promise<SalesReturn | null> {
    if (!this.draft) return null;
    const draft = clone($state.snapshot(this.draft));
    this.busy = true;
    this.error = '';
    try {
      const posted = await this.ids.send('post', draft, (id) =>
        api.returns.post({ draft, client_request_id: id }),
      );
      this.viewing = posted;
      this.draft = null;
      this.mode = 'view';
      await this.run();
      this.persist();
      return posted;
    } catch (e) {
      if (isApiError(e) && Array.isArray(e.details?.['errors'])) {
        this.errors = e.details['errors'] as FieldError[];
      }
      this.error = isApiError(e) ? e.message : t('common.loadFailed');
      return null;
    } finally {
      this.busy = false;
    }
  }
}
