import type { Ymd } from './common';
import type { SalesInvoice } from './documents';

export type DashboardTileKey =
  | 'sales_today'
  | 'sales_cash_credit'
  | 'gross_profit'
  | 'receipts_today'
  | 'cheques_due'
  | 'low_stock'
  | 'negative_stock'
  | 'overdue_receivables'
  | 'payables_week'
  | 'parked_drafts'
  | 'grn_drafts'
  | 'receivables_total'
  | 'payables_total'
  | 'last_backup'
  | 'integrity'
  | 'cash_bank';

export interface DashboardTile {
  key: DashboardTileKey;
  kind: 'money' | 'count' | 'text' | 'datetime';
  value: number | string;
  /** Secondary figure, e.g. credit part of today's sales (cents). */
  secondary?: number;
  tone?: 'normal' | 'warning' | 'danger' | 'good';
}

export interface DashboardData {
  business_date: Ymd;
  tiles: DashboardTile[];
  /** Slice 3: latest invoices for the signed-in role (F18-FR-007 follow-up). */
  recent_invoices: SalesInvoice[];
}
