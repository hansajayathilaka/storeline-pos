// The insurance claim bill screen's state (F09): the bill list, and one bill being edited. The bill has
// no validate command, so its totals and line amounts come back from the backend on each save; the
// screen never prices a line. An issued bill is read-only; a revision is a new draft of it.
import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  Customer,
  InsuranceBill,
  InsuranceBillHeader,
  InsuranceBillStatus,
  InsuranceBillSummary,
  InsurancePrintResult,
  InvoiceLine,
  Item,
  Ymd,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { RequestIds } from '../../lib/util/requestId';

export type BillStatusFilter = 'ALL' | InsuranceBillStatus;
export type InsuranceMode = 'list' | 'edit';

export interface InsuranceFilters {
  query: string;
  insurer: string;
  status: BillStatusFilter;
  from: Ymd;
  to: Ymd;
}

export function emptyHeader(businessDate: Ymd): InsuranceBillHeader {
  return {
    business_date: businessDate,
    customer_id: null,
    claimant_name: '',
    claimant_address: '',
    claimant_phone: '',
    insurer_name: '',
    policy_no: '',
    claim_no: '',
    vehicle_no: '',
    vehicle_model: '',
    notes: '',
  };
}

function newUuid(): string {
  return globalThis.crypto.randomUUID();
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

export class InsuranceState {
  filters = $state<InsuranceFilters>({ query: '', insurer: '', status: 'ALL', from: '', to: '' });
  rows = $state.raw<InsuranceBillSummary[]>([]);
  cursor = $state(0);
  mode = $state<InsuranceMode>('list');
  bill = $state.raw<InsuranceBill | null>(null);
  header = $state<InsuranceBillHeader>(emptyHeader(''));
  lines = $state.raw<InvoiceLine[]>([]);
  /** The chosen customer's name (the backend copies the claimant from the account). */
  customerName = $state('');
  printed = $state.raw<InsurancePrintResult | null>(null);
  requestId = $state('');
  private readonly ids = new RequestIds();
  dirty = $state(false);
  loading = $state(false);
  busy = $state(false);
  error = $state('');

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
  ) {
    const f = saved.filters;
    if (f && typeof f === 'object')
      this.filters = { ...this.filters, ...(f as Partial<InsuranceFilters>) };
    if (typeof saved.cursor === 'number') this.cursor = saved.cursor;
    this.bill = (saved.bill as InsuranceBill | null | undefined) ?? null;
    this.header = saved.header ? (saved.header as InsuranceBillHeader) : emptyHeader(businessDate);
    this.lines = (saved.lines as InvoiceLine[] | undefined) ?? [];
    this.customerName = typeof saved.customerName === 'string' ? saved.customerName : '';
    this.requestId = typeof saved.requestId === 'string' ? saved.requestId : newUuid();
    this.dirty = saved.dirty === true;
    this.mode = saved.mode === 'edit' && this.bill !== null ? 'edit' : 'list';
  }

  private persist(): void {
    this.saved.filters = $state.snapshot(this.filters);
    this.saved.cursor = this.cursor;
    this.saved.mode = this.mode;
    this.saved.bill = this.bill ? $state.snapshot(this.bill) : null;
    this.saved.header = $state.snapshot(this.header);
    this.saved.lines = $state.snapshot(this.lines);
    this.saved.customerName = this.customerName;
    this.saved.requestId = this.requestId;
    this.saved.dirty = this.dirty;
  }

  /** A draft can be edited; an issued or cancelled bill is read-only. */
  get editable(): boolean {
    return this.bill === null || this.bill.status === 'DRAFT';
  }

  setCursor(index: number): void {
    if (this.rows.length === 0) return;
    this.cursor = Math.max(0, Math.min(this.rows.length - 1, index));
    this.persist();
  }

  async run(): Promise<void> {
    this.loading = true;
    this.error = '';
    try {
      const f = this.filters;
      this.rows = await api.insurance.search({
        ...(f.query.trim() ? { query: f.query.trim() } : {}),
        ...(f.insurer.trim() ? { insurer_name: f.insurer.trim() } : {}),
        ...(f.status !== 'ALL' ? { status: f.status } : {}),
        ...(f.from ? { from: f.from } : {}),
        ...(f.to ? { to: f.to } : {}),
        limit: 200,
      });
      this.cursor = Math.min(this.cursor, Math.max(0, this.rows.length - 1));
      this.persist();
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('insurance.failed');
    } finally {
      this.loading = false;
    }
  }

  /** Makes a bill the one being edited (its header, lines and totals as the backend has them). */
  private adopt(bill: InsuranceBill): void {
    this.bill = bill;
    this.header = {
      business_date: bill.business_date,
      customer_id: bill.customer_id,
      claimant_name: bill.claimant_name,
      claimant_address: bill.claimant_address,
      claimant_phone: bill.claimant_phone,
      insurer_name: bill.insurer_name,
      policy_no: bill.policy_no,
      claim_no: bill.claim_no,
      vehicle_no: bill.vehicle_no,
      vehicle_model: bill.vehicle_model,
      notes: bill.notes,
    };
    this.lines = clone(bill.lines);
    this.customerName = bill.customer_id !== null ? bill.claimant_name : '';
    this.mode = 'edit';
    this.dirty = false;
    this.persist();
  }

  newBill(businessDate: Ymd): void {
    this.bill = null;
    this.header = emptyHeader(businessDate);
    this.lines = [];
    this.customerName = '';
    this.requestId = newUuid();
    this.printed = null;
    this.mode = 'edit';
    this.dirty = false;
    this.error = '';
    this.persist();
  }

  async open(row: InsuranceBillSummary | undefined): Promise<boolean> {
    if (!row) return false;
    return this.call(async () => this.adopt(await api.insurance.get({ bill_id: row.id })));
  }

  backToList(): void {
    this.mode = 'list';
    this.bill = null;
    this.printed = null;
    this.error = '';
    this.persist();
  }

  /** Runs one call that answers a bill; the error is shown, the bill is left as it was. */
  private async call(run: () => Promise<void>): Promise<boolean> {
    this.busy = true;
    this.error = '';
    try {
      await run();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('insurance.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  setHeader(change: Partial<InsuranceBillHeader>): void {
    this.header = { ...this.header, ...change };
    this.dirty = true;
    this.persist();
  }

  setCustomer(customer: Customer | null): void {
    this.header = { ...this.header, customer_id: customer?.id ?? null };
    this.customerName = customer?.name ?? '';
    this.dirty = true;
    this.persist();
  }

  /** Adds a line for an item at its selling price and one unit; the backend prices it on save. */
  pick(item: Item): void {
    if (!this.editable) return;
    const next = this.lines.reduce((m, l) => Math.max(m, l.line_no), 0) + 1;
    this.lines = [
      ...this.lines,
      {
        line_no: next,
        item_id: item.id,
        item_code: item.code,
        description: item.description,
        qty: 1000,
        unit: item.unit,
        unit_price: item.selling_price,
        discount_bp: 0,
        discount_amount: 0,
        net_unit_price: item.selling_price,
        amount: 0,
      },
    ];
    this.dirty = true;
    this.persist();
  }

  patchLine(lineNo: number, change: Partial<InvoiceLine>): void {
    this.lines = this.lines.map((l) => (l.line_no === lineNo ? { ...l, ...change } : l));
    this.dirty = true;
    this.persist();
  }

  removeLine(lineNo: number): void {
    this.lines = this.lines.filter((l) => l.line_no !== lineNo);
    this.dirty = true;
    this.persist();
  }

  /** The bill's lines and header as the backend takes them; a stored bill is updated, a new one created. */
  async save(): Promise<boolean> {
    if (!this.editable) {
      this.error = t('insurance.notEditable');
      return false;
    }
    if (this.lines.some((l) => l.qty <= 0)) {
      this.error = t('insurance.qtyPositive');
      return false;
    }
    return this.call(async () => {
      const bill = this.bill
        ? await api.insurance.update({
            bill_id: this.bill.id,
            header: this.header,
            lines: this.lines,
          })
        : await api.insurance.create({
            client_request_id: this.requestId,
            header: this.header,
            lines: this.lines,
          });
      this.adopt(bill);
    });
  }

  /** Issues the bill (numbers it). Unsaved edits are saved first, so the issued bill is what is on screen. */
  async issue(): Promise<boolean> {
    if (this.dirty || this.bill === null) {
      if (!(await this.save())) return false;
    }
    if (!this.bill) return false;
    const id = this.bill.id;
    return this.call(async () => this.adopt(await api.insurance.issue({ bill_id: id })));
  }

  /** A revision of an issued bill: a new draft that replaces it when issued (F09-FR-004). */
  async revise(): Promise<boolean> {
    if (!this.bill) return false;
    const id = this.bill.id;
    return this.call(async () => this.adopt(await api.insurance.revise({ bill_id: id })));
  }

  async cancelBill(reason: string): Promise<boolean> {
    if (!this.bill) return false;
    const id = this.bill.id;
    return this.call(async () => this.adopt(await api.insurance.cancel({ bill_id: id, reason })));
  }

  /** Prints one copy of the saved bill; each print counts (the printed count goes up). */
  async print(): Promise<boolean> {
    if (!this.bill) return false;
    const id = this.bill.id;
    return this.call(async () => {
      this.printed = await api.insurance.print({ bill_id: id });
      this.adopt(await api.insurance.get({ bill_id: id }));
    });
  }

  /** A new draft bill with the lines of a posted invoice (F09-FR-003). The invoice is unchanged. */
  async fromInvoice(invoiceId: number): Promise<boolean> {
    return this.call(async () => {
      this.adopt(
        await this.ids.send('from-invoice', invoiceId, (id) =>
          api.insurance.fromInvoice({ client_request_id: id, invoice_id: invoiceId }),
        ),
      );
    });
  }

  /** Canonical status label key of a bill (the list and the banner read it). */
  statusKey(status: InsuranceBillStatus): string {
    return `insurance.status.${status}`;
  }
}
