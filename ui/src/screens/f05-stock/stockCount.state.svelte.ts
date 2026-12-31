// The stock count screen's state (F05-FR-020..026): one count at a time, its typed quantities, the
// items picked but not yet counted, and the calls that change it. Each write reads the whole count
// back from the backend, so the screen never guesses a total. Saves go one line at a time so an
// opening-count approval can be asked for the item it names (approval is bound to the item).
import { api } from '../../lib/api/client';
import { isApiError } from '../../lib/api/transport';
import type {
  CountMode,
  CountScopeInput,
  Item,
  Milli,
  StockCount,
  StockCountVariance,
  UncountedMode,
  Ymd,
} from '../../lib/api/types';
import { t } from '../../lib/i18n';
import { RequestIds } from '../../lib/util/requestId';

/** An item picked for the count but not yet counted (the first save creates its line). */
export interface PickedItem {
  id: number;
  code: string;
  description: string;
  unit: string;
  bin: string;
}

export interface CountSetup {
  mode: CountMode;
  businessDate: Ymd;
  category: string;
  make: string;
  binFrom: string;
  binTo: string;
  note: string;
}

export type SaveOutcome =
  { ok: true } | { ok: false; approvalFor: number } | { ok: false; error: string };

export function defaultCountSetup(businessDate: Ymd): CountSetup {
  return {
    mode: 'NORMAL',
    businessDate,
    category: '',
    make: '',
    binFrom: '',
    binTo: '',
    note: '',
  };
}

function clone<T>(value: T): T {
  return JSON.parse(JSON.stringify(value)) as T;
}

function newUuid(): string {
  return globalThis.crypto.randomUUID();
}

export class StockCountState {
  setup = $state<CountSetup>(defaultCountSetup(''));
  count = $state.raw<StockCount | null>(null);
  /** Typed counted quantity per item (thousandths); `null` = cleared, not counted. */
  typed = $state.raw<Record<number, Milli | null>>({});
  /** Typed unit cost per item (cents) for a gain or opening line. */
  costs = $state.raw<Record<number, number | null>>({});
  picked = $state.raw<PickedItem[]>([]);
  variance = $state.raw<StockCountVariance | null>(null);
  uncounted = $state<UncountedMode>('KEEP');
  /** A new request id per count, so a repeated create answers the same count. */
  requestId = $state('');
  /** The post has its own id: the backend refuses the id of the create for another command. */
  private readonly ids = new RequestIds();
  loading = $state(false);
  busy = $state(false);
  error = $state('');

  constructor(
    private readonly saved: Record<string, unknown>,
    businessDate: Ymd,
  ) {
    const stored = saved.setup;
    this.setup =
      stored && typeof stored === 'object'
        ? { ...defaultCountSetup(businessDate), ...(stored as Partial<CountSetup>) }
        : defaultCountSetup(businessDate);
    this.count = (saved.count as StockCount | null | undefined) ?? null;
    this.requestId = typeof saved.requestId === 'string' ? saved.requestId : newUuid();
    if (this.count) this.resetTyped(this.count);
    this.picked = (saved.picked as PickedItem[] | undefined) ?? [];
  }

  private persist(): void {
    this.saved.setup = $state.snapshot(this.setup);
    this.saved.count = this.count ? $state.snapshot(this.count) : null;
    this.saved.requestId = this.requestId;
    this.saved.picked = $state.snapshot(this.picked);
  }

  /** The typed quantities start from what the count holds. */
  private resetTyped(count: StockCount): void {
    this.typed = Object.fromEntries(count.lines.map((l) => [l.item_id, l.counted_qty]));
    this.costs = Object.fromEntries(count.lines.map((l) => [l.item_id, l.unit_cost]));
  }

  get isOpen(): boolean {
    return (
      this.count !== null && this.count.status !== 'POSTED' && this.count.status !== 'CANCELLED'
    );
  }

  /** Lines whose typed quantity (or cost) differs from what is saved, plus the picked items. */
  dirtyItemIds(): number[] {
    const count = this.count;
    if (!count) return [];
    const ids = new Set<number>();
    for (const p of this.picked) {
      if (this.typed[p.id] !== null && this.typed[p.id] !== undefined) ids.add(p.id);
    }
    for (const line of count.lines) {
      const typed = this.typed[line.item_id] ?? null;
      if (typed !== null && typed !== line.counted_qty) ids.add(line.item_id);
      if (
        typed !== null &&
        this.costs[line.item_id] !== undefined &&
        this.costs[line.item_id] !== line.unit_cost
      ) {
        ids.add(line.item_id);
      }
    }
    return [...ids];
  }

  get dirty(): boolean {
    return this.dirtyItemIds().length > 0;
  }

  async start(): Promise<boolean> {
    this.busy = true;
    this.error = '';
    try {
      const scope: CountScopeInput = {
        ...(this.setup.category ? { category: this.setup.category } : {}),
        ...(this.setup.make ? { make: this.setup.make } : {}),
        ...(this.setup.binFrom.trim() ? { bin_from: this.setup.binFrom.trim() } : {}),
        ...(this.setup.binTo.trim() ? { bin_to: this.setup.binTo.trim() } : {}),
      };
      const count = await api.stockCounts.create({
        client_request_id: this.requestId,
        mode: this.setup.mode,
        scope,
        business_date: this.setup.businessDate,
        ...(this.setup.note.trim() ? { note: this.setup.note.trim() } : {}),
      });
      this.adopt(count);
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  async open(id: number): Promise<boolean> {
    this.loading = true;
    this.error = '';
    try {
      this.adopt(await api.stockCounts.get({ count_id: id }));
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.loading = false;
    }
  }

  /**
   * Makes this count the screen's count (its lines and typed quantities). A write keeps the picked items
   * that are not yet in the count; a fresh start or open drops them.
   */
  private adopt(count: StockCount, keepPicked = false): void {
    this.count = count;
    const inCount = new Set(count.lines.map((l) => l.item_id));
    this.picked = keepPicked ? this.picked.filter((p) => !inCount.has(p.id)) : [];
    this.variance = null;
    this.resetTyped(count);
    for (const p of this.picked) this.typed = { ...this.typed, [p.id]: this.typed[p.id] ?? null };
    this.persist();
  }

  /** Adds a picked item to the count's list; it is counted when its quantity is typed and saved. */
  pick(item: Item): void {
    if (!this.count || !this.isOpen) return;
    if (this.count.lines.some((l) => l.item_id === item.id)) return;
    if (this.picked.some((p) => p.id === item.id)) return;
    this.picked = [
      ...this.picked,
      {
        id: item.id,
        code: item.code,
        description: item.description,
        unit: item.unit,
        bin: item.bin_location,
      },
    ];
    this.typed = { ...this.typed, [item.id]: null };
    this.persist();
  }

  setQty(itemId: number, qty: Milli | null): void {
    this.typed = { ...this.typed, [itemId]: qty };
  }

  setCost(itemId: number, cents: number | null): void {
    this.costs = { ...this.costs, [itemId]: cents };
  }

  /**
   * Saves every changed line, one call per line. An opening-count recount needs an approval for its
   * item: the save stops there and names the item, and the caller retries with the token.
   */
  async save(tokens: Record<number, string> = {}): Promise<SaveOutcome> {
    const count = this.count;
    if (!count || !this.isOpen) return { ok: false, error: t('stockCount.notOpen') };
    // The plan is fixed before the first call: each save re-reads the count, which resets the typed values.
    const plan = this.dirtyItemIds()
      .filter((id) => this.typed[id] !== null && this.typed[id] !== undefined)
      .map((id) => ({ id, qty: this.typed[id] as Milli, cost: this.costs[id] ?? null }));
    this.busy = true;
    this.error = '';
    let at = -1;
    try {
      for (const line of plan) {
        at = line.id;
        const current = await api.stockCounts.addLines({
          count_id: count.id,
          lines: [
            {
              item_id: line.id,
              counted_qty: line.qty,
              ...(line.cost !== null ? { unit_cost: line.cost } : {}),
              ...(tokens[line.id] ? { approval_token: tokens[line.id] } : {}),
            },
          ],
        });
        this.adopt(current, true);
      }
      return { ok: true };
    } catch (e) {
      if (isApiError(e) && e.code === 'APPROVAL_REQUIRED') {
        return { ok: false, approvalFor: at };
      }
      const message = isApiError(e) ? e.message : t('stockCount.failed');
      this.error = message;
      return { ok: false, error: message };
    } finally {
      this.busy = false;
    }
  }

  /**
   * Scans a barcode into the count (adds `qty`, one unit by default). Typed quantities are reset by the
   * re-read, so the screen saves the changed lines before it scans.
   */
  async scan(barcode: string, qty: Milli | undefined): Promise<boolean> {
    const count = this.count;
    if (!count || !this.isOpen) return false;
    this.busy = true;
    this.error = '';
    try {
      this.adopt(
        await api.stockCounts.scan({
          count_id: count.id,
          barcode,
          ...(qty !== undefined ? { qty } : {}),
        }),
        true,
      );
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  async loadVariance(): Promise<boolean> {
    const count = this.count;
    if (!count) return false;
    this.busy = true;
    this.error = '';
    try {
      this.variance = await api.stockCounts.variance({ count_id: count.id });
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Posts the count (F05-FR-023). The post date is the business date of the count's posting day. */
  async post(): Promise<boolean> {
    const count = this.count;
    if (!count || !this.isOpen) return false;
    this.busy = true;
    this.error = '';
    try {
      const body = { count_id: count.id, uncounted: this.uncounted };
      const res = await this.ids.send('post', body, (id) =>
        api.stockCounts.post({ client_request_id: id, ...body }),
      );
      this.count = $state.snapshot(res.count);
      this.variance = null;
      this.persist();
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  async cancel(): Promise<boolean> {
    const count = this.count;
    if (!count || !this.isOpen) return false;
    this.busy = true;
    this.error = '';
    try {
      this.adopt(await api.stockCounts.cancel({ count_id: count.id }));
      return true;
    } catch (e) {
      this.error = isApiError(e) ? e.message : t('stockCount.failed');
      return false;
    } finally {
      this.busy = false;
    }
  }

  /** Leaves the count (posted or cancelled, or abandoned) for a new one. */
  newCount(): void {
    this.count = null;
    this.picked = [];
    this.typed = {};
    this.costs = {};
    this.variance = null;
    this.requestId = newUuid();
    this.error = '';
    this.persist();
  }

  /** A copy of the count for read-only use in the screen. */
  snapshot(): StockCount | null {
    return this.count ? clone(this.count) : null;
  }
}
