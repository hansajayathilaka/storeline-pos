import type {
  ArEntry,
  ArOpenItem,
  BackupInfo,
  CashUp,
  CompanyProfile,
  Customer,
  InvoiceDraft,
  Item,
  Mechanic,
  NumberSeries,
  Receipt,
  SalesInvoice,
  PrinterProfile,
  RefData,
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
import { buildCustomers, buildSuppliers } from './seed/customers';
import { buildItems } from './seed/items';
import { buildInvoices } from './seed/invoices';
import { buildMechanics } from './seed/mechanics';
import { buildRefData } from './seed/refdata';
import { buildRoles } from './seed/roles';
import { buildSettings } from './seed/settings';
import { SEED_USERS } from './seed/users';

/** Bump when the seed changes; a different version discards the saved snapshot (plan §7). */
export const SEED_VERSION = 3;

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
  refdata: RefData;
  items: Item[];
  stock_movements: StockMovement[];
  customers: Customer[];
  suppliers: Supplier[];
  mechanics: Mechanic[];
  sales_invoices: SalesInvoice[];
  sales_drafts: { draft_id: string; user_id: number; updated_at: Iso; draft: InvoiceDraft }[];
  ar_open_items: ArOpenItem[];
  ar_entries: ArEntry[];
  receipts: Receipt[];
  cash_ups: CashUp[];
  backups: BackupInfo[];
  sessions: SessionRecord[];
  approvals: ApprovalRecord[];
  /** Failed-login counters by upper-case user code (F01-AC-003, simulated). */
  login_attempts: Record<string, { count: number; locked_until: number }>;
}

export function buildSeed(today: Ymd = todayColombo()): DbState {
  const suppliers = buildSuppliers();
  const { items, movements } = buildItems(suppliers.length, addDays(today, -60));
  const customers = buildCustomers();
  const { invoices, saleMovements, drafts } = buildInvoices(items, customers, today, movements);
  const { open_items, entries } = buildAr(customers, today);
  const backups: BackupInfo[] = Array.from({ length: 14 }, (_, i) => ({
    id: 14 - i,
    // 02:00 Asia/Colombo = 20:30 UTC the evening before.
    finished_at: `${addDays(today, -i - 1)}T20:30:00Z`,
    ok: true,
    size_bytes: 4_800_000 + i * 31_000,
    kind: 'AUTO' as const,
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
    items,
    stock_movements: [...movements, ...saleMovements],
    customers,
    suppliers,
    mechanics: buildMechanics(),
    sales_invoices: invoices,
    sales_drafts: drafts,
    ar_open_items: open_items,
    ar_entries: entries,
    receipts: [],
    cash_ups: [],
    backups,
    sessions: [],
    approvals: [],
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
