// Inventory and item-card DTOs for slice 4 (F04 §5–§7, F05 §4). Shaped like the ts-rs output (PA-15).
import type { Cents, Iso, Milli, Ymd } from './common';
import type { Item, StockMovement } from './master';

export interface ItemPriceChange {
  changed_at: Iso;
  changed_by: string;
  field: 'selling_price' | 'last_cost' | 'margin_bp' | string;
  old_value: number | null;
  new_value: number | null;
  source: string;
}

export interface ItemPurchase {
  business_date: Ymd;
  supplier_name: string;
  grn_no: string;
  qty: Milli;
  unit_cost: Cents;
  landed_unit_cost: Cents;
}

export interface ItemSale {
  business_date: Ymd;
  invoice_no: string;
  qty: Milli;
  unit_price: Cents;
  amount: Cents;
}

/** F04-FR-009: on-hand, FIFO value, recent purchases and sales, price history. Cost data gated. */
export interface ItemCard {
  item: Item;
  on_hand: Milli;
  fifo_value?: Cents;
  avg_monthly_sales: Milli;
  last_purchases: ItemPurchase[];
  last_sales: ItemSale[];
  price_history: ItemPriceChange[];
  can_see_cost: boolean;
}

export interface ItemsWriteFields {
  code: string;
  part_no?: string;
  description: string;
  make: string;
  category: string;
  unit: string;
  unit_allows_decimals?: boolean;
  is_stock?: boolean;
  bin_location?: string;
  selling_price?: Cents;
  min_price?: Cents | null;
  reorder_level?: Milli;
  reorder_qty?: Milli;
  preferred_supplier_id?: number | null;
  is_active?: boolean;
}

export type ItemsCreateRequest = ItemsWriteFields;

export interface ItemsUpdateRequest extends ItemsWriteFields {
  id: number;
  row_version?: number;
}

export interface ItemSuggestCodeRequest {
  category?: string;
  model?: string;
  type_letter?: 'M' | 'T' | 'G';
}

export interface ItemSuggestCodeResult {
  code: string;
}

export interface StockOnHandRequest {
  item_ids?: number[];
  query?: string;
  category?: string;
  make?: string;
  low_only?: boolean;
}

export interface StockOnHandRow {
  item_id: number;
  code: string;
  description: string;
  category: string;
  make: string;
  unit: string;
  on_hand: Milli;
  reorder_level: Milli;
  reorder_qty: Milli;
  below_reorder: boolean;
  negative: boolean;
  fifo_value?: Cents;
}

export interface StockHistoryRequest {
  item_id: number;
  from?: Ymd;
  to?: Ymd;
}

export interface StockHistoryRow extends StockMovement {
  running_balance: Milli;
  /** Cost value of the movement, gated by items.view_cost. */
  value?: Cents;
}

export interface StockHistoryResult {
  item_id: number;
  code: string;
  description: string;
  unit: string;
  opening_qty: Milli;
  closing_qty: Milli;
  rows: StockHistoryRow[];
  can_see_cost: boolean;
}

export interface StockValuationRequest {
  as_of?: Ymd;
  category?: string;
  make?: string;
}

export interface StockValuationRow {
  item_id: number;
  code: string;
  description: string;
  category: string;
  make: string;
  on_hand: Milli;
  fifo_value?: Cents;
}

export interface StockValuationResult {
  as_of: Ymd;
  rows: StockValuationRow[];
  total_qty: Milli;
  total_value?: Cents;
}
