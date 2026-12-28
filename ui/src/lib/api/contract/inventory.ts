// Inventory and item-card DTOs for slice 4 (F04 §5–§7, F05 §4). Shaped like the ts-rs output (PA-15).
import type { Cents, Iso, Milli, Warning, Ymd } from './common';
import type { FitmentInput, Item, StockMovement } from './master';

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
  unit: string;
  unit_allows_decimals?: boolean;
  is_stock?: boolean;
  bin_location?: string;
  selling_price?: Cents;
  min_price?: Cents | null;
  reorder_level?: Milli;
  reorder_qty?: Milli;
  preferred_supplier_id?: number | null;
  /** Default tax code (F17-FR-004); not sent when null. */
  tax_code_id?: number | null;
  is_active?: boolean;
}

export interface ItemsCreateRequest extends ItemsWriteFields {
  /** Made once per dialog and reused on a retry (CLAUDE.md rule 9). */
  client_request_id: string;
  category_id: number;
  make_id?: number | null;
  fitments?: FitmentInput[];
}

/** Make, category and vehicles are sent only when changed (F04-BR-010). */
export interface ItemsUpdateRequest extends ItemsWriteFields {
  id: number;
  row_version?: number;
  category_id?: number;
  /** `null` clears the make (F04-FR-017). */
  make_id?: number | null;
  fitments?: FitmentInput[];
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

// ── F05 stock counts (F05-FR-020..026) ────────────────────────────────────────

/** `NORMAL` is a stock-taking; `OPENING` is the go-live count (F05-FR-025). */
export type CountMode = 'NORMAL' | 'OPENING';
export type CountStatus = 'DRAFT' | 'COUNTING' | 'POSTED' | 'CANCELLED';
/** What posting does with items that were not counted (F05-FR-022). */
export type UncountedMode = 'KEEP' | 'ZERO';

/** The scope of a count as the screen sends it: category and make by name (the bridge resolves them). */
export interface CountScopeInput {
  category?: string;
  make?: string;
  bin_from?: string;
  bin_to?: string;
  item_ids?: number[];
}

export interface CountLine {
  id: number;
  line_no: number;
  item_id: number;
  code: string;
  description: string;
  bin: string;
  unit: string;
  /** Quantity when the count started (0 for an opening count). */
  system_qty: Milli;
  /** `null` when the item has not been counted yet. */
  counted_qty: Milli | null;
  /** Cents per unit for a gain or opening line; `null` uses the last cost. Hidden without items.view_cost. */
  unit_cost: Cents | null;
  last_cost: Cents | null;
  note: string;
  /** An Owner approval was used to count this item again in an opening count. */
  approved: boolean;
}

export interface StockCount {
  id: number;
  /** `CNT-000001`, given when posted. */
  number: string | null;
  mode: CountMode;
  status: CountStatus;
  business_date: Ymd;
  zero_uncounted: boolean;
  note: string;
  line_count: number;
  counted_count: number;
  posted_at: Iso | null;
  row_version: number;
  lines: CountLine[];
}

export interface StockCountCreateRequest {
  client_request_id: string;
  mode: CountMode;
  scope: CountScopeInput;
  business_date?: Ymd;
  note?: string;
}

export interface StockCountLineInput {
  item_id: number;
  /** The total counted for the item (set, not added). */
  counted_qty: Milli;
  unit_cost?: Cents;
  note?: string;
  /** Owner approval for counting an item again in an opening count. */
  approval_token?: string;
}

export interface StockCountAddLinesRequest {
  count_id: number;
  lines: StockCountLineInput[];
}

export interface StockCountScanRequest {
  count_id: number;
  barcode: string;
  /** Thousandths to add; default one unit. */
  qty?: Milli;
  approval_token?: string;
}

export interface StockCountIdRequest {
  count_id: number;
}

export interface StockCountVarianceRow {
  item_id: number;
  code: string;
  description: string;
  system_qty: Milli;
  counted_qty: Milli | null;
  difference: Milli | null;
  /** Estimated at last cost; posting uses FIFO for losses (F05-FR-023). */
  value: Cents | null;
}

export interface StockCountVariance {
  count_id: number;
  rows: StockCountVarianceRow[];
  uncounted: number;
  gain_value: Cents | null;
  loss_value: Cents | null;
}

export interface StockCountPostRequest {
  client_request_id: string;
  count_id: number;
  uncounted: UncountedMode;
  business_date?: Ymd;
}

export interface StockCountPostResult {
  count: StockCount;
  movements: number;
  gain_value: Cents | null;
  loss_value: Cents | null;
}

// ── F05 stock adjustments (F05-FR-030/031) ────────────────────────────────────

export type AdjustmentReason =
  'DAMAGED' | 'LOST' | 'FOUND' | 'WARRANTY_REPLACEMENT' | 'OWN_USE' | 'OTHER';
export type AdjustmentStatus = 'DRAFT' | 'POSTED';

export interface AdjustmentLineInput {
  item_id: number;
  /** Signed thousandths: positive adds stock, negative removes it. */
  qty: Milli;
  unit_cost?: Cents;
  note?: string;
}

export interface AdjustmentLine {
  id: number;
  line_no: number;
  item_id: number;
  code: string;
  description: string;
  unit: string;
  qty: Milli;
  unit_cost: Cents | null;
  last_cost: Cents | null;
  note: string;
  stock_movement_id: number | null;
}

export interface StockAdjustment {
  id: number;
  /** `ADJ-000001`, given when posted. */
  number: string | null;
  reason: AdjustmentReason;
  status: AdjustmentStatus;
  business_date: Ymd;
  note: string;
  lines: AdjustmentLine[];
  posted_at: Iso | null;
  row_version: number;
}

export interface StockAdjustmentCreateRequest {
  client_request_id: string;
  reason: AdjustmentReason;
  business_date?: Ymd;
  note?: string;
  lines: AdjustmentLineInput[];
}

export interface StockAdjustmentUpdateRequest {
  adjustment_id: number;
  row_version?: number;
  reason: AdjustmentReason;
  note?: string;
  lines: AdjustmentLineInput[];
}

export interface StockAdjustmentIdRequest {
  adjustment_id: number;
}

export interface StockAdjustmentPostRequest {
  client_request_id: string;
  adjustment_id: number;
  /** Warning keys the user confirmed. The bridge never acknowledges on the user's behalf. */
  acknowledged_warnings: string[];
  /** Supervisor approval for a posting that takes stock below zero. */
  approval_token?: string;
}

export interface StockAdjustmentPostResult {
  adjustment: StockAdjustment;
  movements: number;
  gain_value: Cents | null;
  loss_value: Cents | null;
  warnings: Warning[];
}
