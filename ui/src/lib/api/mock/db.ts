import type {
  ApEntry,
  ApOpenItem,
  ArEntry,
  ArOpenItem,
  AuditEntry,
  BackupInfo,
  CashUp,
  CompanyProfile,
  Cheque,
  CommissionEntry,
  Customer,
  Grn,
  GrnDraft,
  InvoiceDraft,
  Item,
  Mechanic,
  NumberSeries,
  Quotation,
  Receipt,
  ReportPreset,
  SalesInvoice,
  SalesReturn,
  PrinterProfile,
  RefData,
  RefListEntry,
  RefListKind,
  Role,
  RoleCode,
  SettingDef,
  StockMovement,
  Supplier,
  Ymd,
  Iso,
} from '../types';
import { addDays, daysBetween, todayColombo } from '../../format/date';
import { COMPANY, PRINTER_PROFILES, buildNumberSeries } from './seed/company';
import { buildAr } from './seed/ar';
import { buildAp } from './seed/payables';
import { buildCustomers, buildSuppliers } from './seed/customers';
import { buildItems } from './seed/items';
import { buildInvoices } from './seed/invoices';
import { buildGrns, type SeededPriceChange } from './seed/purchasing';
import { buildMechanics } from './seed/mechanics';
import { buildRefData, buildRefEntries } from './seed/refdata';
import { buildRoles } from './seed/roles';
import { buildSettings } from './seed/settings';
import { buildP1 } from './seed/p1';
import { SEED_USERS } from './seed/users';

/** Bump when the seed changes; a different version discards the saved snapshot (plan §7). */
export const SEED_VERSION = 7;

export interface StoredUser {
  id: number;
  code: string;
  full_name: string;
  role_code: RoleCode;
  secret: string;
  is_active: boolean;
  last_login_at: Iso | null;
}

export interface SessionRecord {
  token: string;
  user_id: number;
  created_at: Iso;
}

export interface ApprovalRecord {
  token: string;
  action: string;
  approver_id: number;
  reason: string;
  expires_at: Iso;
  used: boolean;
  /** The entity the token is bound to; absent for an unbound approval. */
  bound_type?: string;
  bound_id?: number;
}

export interface DbState {
  seed_version: number;
  /** The business date the seed was built for; dates are rebased when the real day changes. */
  anchor_date: Ymd;
  users: StoredUser[];
  roles: Role[];
  company: CompanyProfile;
  settings: SettingDef[];
  number_series: NumberSeries[];
  printer_profiles: PrinterProfile[];
  refdata: Pick<RefData, 'banks' | 'units'>;
  /** Makes, categories, vehicle brands and models, inactive ones included. */
  ref_entries: RefListEntry[];
  items: Item[];
  stock_movements: StockMovement[];
  customers: Customer[];
  suppliers: Supplier[];
  mechanics: Mechanic[];
  sales_invoices: SalesInvoice[];
  sales_drafts: { draft_id: string; user_id: number; updated_at: Iso; draft: InvoiceDraft }[];
  grns: Grn[];
  grn_drafts: { draft_id: string; user_id: number; updated_at: Iso; draft: GrnDraft }[];
  price_history: SeededPriceChange[];
  /** F08 quotations (slice 6). */
  quotations: Quotation[];
  /** F07 sales returns (slice 6). */
  sales_returns: SalesReturn[];
  /** F11 cheques received and issued. */
  cheques: Cheque[];
  /** F15 commission entries. */
  commission_entries: CommissionEntry[];
  ar_open_items: ArOpenItem[];
  ar_entries: ArEntry[];
  ap_open_items: ApOpenItem[];
  ap_entries: ApEntry[];
  receipts: Receipt[];
  cash_ups: CashUp[];
  backups: BackupInfo[];
  sessions: SessionRecord[];
  approvals: ApprovalRecord[];
  report_presets: ReportPreset[];
  /** F21 audit trail written by the mock administration commands. */
  audit_log: AuditEntry[];
  /** Failed-login counters by upper-case user code (F01-AC-003, simulated). */
  login_attempts: Record<string, { count: number; locked_until: number }>;
}

/** Give each seeded item the ids of the make, category and vehicles it names. */
function linkItems(items: Item[], entries: RefListEntry[]): RefListEntry[] {
  const find = (kind: RefListKind, name: string, brandId: number | null = null) =>
    entries.find(
      (e) =>
        e.kind === kind &&
        e.name.toLowerCase() === name.toLowerCase() &&
        (brandId === null || e.brand_id === brandId),
    )?.id ?? null;
  for (const item of items) {
    item.make_id = find('MAKE', item.make);
    item.category_id =
      entries.find((e) => e.kind === 'CATEGORY' && e.short_code === item.category)?.id ?? null;
    item.fitments = item.fitments.map((f) => {
      const brand_id = f.is_universal ? null : find('VEHICLE_BRAND', f.brand);
      const model_id = f.model === null ? null : find('VEHICLE_MODEL', f.model, brand_id);
      return { ...f, brand_id, model_id };
    });
  }
  return entries;
}

export function buildSeed(today: Ymd = todayColombo()): DbState {
  const suppliers = buildSuppliers();
  const { items, movements } = buildItems(suppliers.length, addDays(today, -60));
  const customers = buildCustomers();
  const { invoices, saleMovements, drafts } = buildInvoices(items, customers, today, movements);
  const grnSeed = buildGrns(items, suppliers, today);
  const { open_items, entries } = buildAr(customers, today);
  const ap = buildAp(suppliers, today);
  const mechanics = buildMechanics();
  const p1 = buildP1({
    today,
    items,
    customers,
    suppliers,
    mechanics,
    invoices,
    grns: grnSeed.grns,
  });
  const backups: BackupInfo[] = Array.from({ length: 14 }, (_, i) => ({
    id: 14 - i,
    // 02:00 Asia/Colombo = 20:30 UTC the evening before.
    finished_at: `${addDays(today, -i - 1)}T20:30:00Z`,
    ok: true,
    size_bytes: 4_800_000 + i * 31_000,
    kind: 'AUTO' as const,
    file_name: `shop_${addDays(today, -i - 1).replace(/-/g, '')}_0200.bmbak`,
    pruned: false,
    sha256: `${(i + 1).toString(16).padStart(8, '0')}${'a1b2c3d4'.repeat(7)}`,
    verified: i !== 11,
    targets: ['C:\\Storeline\\Backups'],
  }));
  return {
    seed_version: SEED_VERSION,
    anchor_date: today,
    users: SEED_USERS.map((u) => ({
      id: u.id,
      code: u.code,
      full_name: u.full_name,
      role_code: u.role,
      secret: u.secret,
      is_active: true,
      last_login_at: null,
    })),
    roles: buildRoles(),
    company: { ...COMPANY },
    settings: buildSettings(),
    number_series: buildNumberSeries(),
    printer_profiles: PRINTER_PROFILES.map((p) => ({ ...p })),
    refdata: buildRefData(),
    ref_entries: linkItems(items, buildRefEntries()),
    items,
    stock_movements: [...movements, ...saleMovements, ...grnSeed.movements],
    customers,
    suppliers,
    mechanics,
    sales_invoices: invoices,
    sales_drafts: drafts,
    grns: grnSeed.grns,
    grn_drafts: grnSeed.drafts,
    price_history: grnSeed.priceHistory,
    quotations: p1.quotations,
    sales_returns: p1.sales_returns,
    cheques: p1.cheques,
    commission_entries: p1.commission_entries,
    ar_open_items: open_items,
    ar_entries: entries,
    ap_open_items: ap.open_items,
    ap_entries: ap.entries,
    receipts: [],
    cash_ups: [],
    backups,
    sessions: [],
    approvals: [],
    report_presets: [],
    audit_log: p1.audit_log,
    login_attempts: {},
  };
}

/** Shift every stored business date by `days`. Slices that add dated tables must register them here. */
export function rebaseDates(db: DbState, days: number): void {
  if (days === 0) return;
  db.anchor_date = addDays(db.anchor_date, days);
  for (const m of db.stock_movements) m.business_date = addDays(m.business_date, days);
  for (const i of db.sales_invoices) {
    i.business_date = addDays(i.business_date, days);
    i.posted_at = new Date(Date.parse(i.posted_at) + days * 86_400_000).toISOString();
  }
  for (const d of db.sales_drafts) {
    d.updated_at = new Date(Date.parse(d.updated_at) + days * 86_400_000).toISOString();
    d.draft.business_date = addDays(d.draft.business_date, days);
  }
  for (const g of db.grns) {
    g.business_date = addDays(g.business_date, days);
    g.supplier_invoice_date = addDays(g.supplier_invoice_date, days);
    g.posted_at = new Date(Date.parse(g.posted_at) + days * 86_400_000).toISOString();
  }
  for (const d of db.grn_drafts) {
    d.updated_at = new Date(Date.parse(d.updated_at) + days * 86_400_000).toISOString();
    d.draft.business_date = addDays(d.draft.business_date, days);
    d.draft.supplier_invoice_date = addDays(d.draft.supplier_invoice_date, days);
  }
  for (const h of db.price_history)
    h.changed_at = new Date(Date.parse(h.changed_at) + days * 86_400_000).toISOString();
  for (const i of db.ap_open_items) {
    i.doc_date = addDays(i.doc_date, days);
    i.due_date = addDays(i.due_date, days);
  }
  for (const e of db.ap_entries) e.business_date = addDays(e.business_date, days);
  for (const i of db.ar_open_items) {
    i.doc_date = addDays(i.doc_date, days);
    i.due_date = addDays(i.due_date, days);
  }
  for (const e of db.ar_entries) e.business_date = addDays(e.business_date, days);
  for (const r of db.receipts) {
    r.business_date = addDays(r.business_date, days);
    r.posted_at = new Date(Date.parse(r.posted_at) + days * 86_400_000).toISOString();
  }
  for (const c of db.cash_ups) {
    c.business_date = addDays(c.business_date, days);
    c.posted_at = new Date(Date.parse(c.posted_at) + days * 86_400_000).toISOString();
  }
  for (const q of db.quotations) {
    q.business_date = addDays(q.business_date, days);
    q.valid_until = addDays(q.valid_until, days);
    q.created_at = new Date(Date.parse(q.created_at) + days * 86_400_000).toISOString();
  }
  for (const r of db.sales_returns) {
    r.business_date = addDays(r.business_date, days);
    r.posted_at = new Date(Date.parse(r.posted_at) + days * 86_400_000).toISOString();
  }
  for (const c of db.cheques) {
    c.cheque_date = addDays(c.cheque_date, days);
    c.received_date = addDays(c.received_date, days);
  }
  for (const e of db.commission_entries) e.business_date = addDays(e.business_date, days);
  for (const a of db.audit_log) a.at = new Date(Date.parse(a.at) + days * 86_400_000).toISOString();
}

/** Align a loaded snapshot with today so the demo always looks current. */
export function alignToToday(db: DbState, today: Ymd = todayColombo()): void {
  const delta = daysBetween(db.anchor_date, today);
  if (delta !== 0) {
    rebaseDates(db, delta);
    for (const b of db.backups)
      b.finished_at = new Date(Date.parse(b.finished_at) + delta * 86_400_000).toISOString();
  }
}

/** Σ movements per item. */
export function onHandMap(db: DbState): Map<number, number> {
  const map = new Map<number, number>();
  for (const m of db.stock_movements) map.set(m.item_id, (map.get(m.item_id) ?? 0) + m.qty);
  return map;
}
