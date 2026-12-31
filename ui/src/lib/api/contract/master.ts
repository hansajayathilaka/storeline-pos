import type { Bp, Cents, Milli, Ymd } from './common';

/** A vehicle chosen for an item: universal, all models of a brand, or one model. */
export interface FitmentInput {
  brand_id: number | null;
  model_id: number | null; // null = all models of the brand
  is_universal: boolean;
}

export interface Fitment extends FitmentInput {
  brand: string;
  model: string | null;
}

/** F17-FR-004: a registered party carries its tax number; the other statuses carry none. */
export type TaxStatus = 'REGISTERED' | 'UNREGISTERED' | 'EXEMPT';

export interface Item {
  id: number;
  code: string;
  part_no: string;
  description: string;
  make_id: number | null;
  make: string;
  category_id: number | null;
  category: string;
  unit: string;
  unit_allows_decimals: boolean;
  is_stock: boolean;
  bin_location: string;
  selling_price: Cents;
  min_price: Cents | null;
  last_cost: Cents;
  margin_bp: Bp;
  last_supplier_discount_bp: Bp;
  reorder_level: Milli;
  reorder_qty: Milli;
  preferred_supplier_id: number | null;
  /** Default tax code (F17-FR-004); null when none is set. */
  tax_code_id: number | null;
  barcodes: string[];
  fitments: Fitment[];
  equivalent_ids: number[];
  is_active: boolean;
  row_version: number;
}

export interface ItemSearchHit {
  id: number;
  code: string;
  description: string;
  make: string;
  vehicles: string;
  bin_location: string;
  on_hand: Milli;
  selling_price: Cents;
  last_cost?: Cents; // only with items.view_cost
  /** F04-FR-006 / PA-13: equivalents shown as indented rows. */
  equivalents?: EquivalentHit[];
}

export interface EquivalentHit {
  id: number;
  code: string;
  description: string;
  on_hand: Milli;
  selling_price: Cents;
  bin_location: string;
}

export interface ItemsSearchRequest {
  query: string;
  limit?: number;
  in_stock_only?: boolean;
  category_id?: number;
  make_id?: number;
  vehicle_model_id?: number;
  vehicle_brand_id?: number;
}

export interface StockMovement {
  id: number;
  item_id: number;
  business_date: Ymd;
  type:
    | 'OPENING'
    | 'GRN'
    | 'PURCHASE_RETURN'
    | 'SALE'
    | 'SALE_RETURN'
    | 'COUNT_GAIN'
    | 'COUNT_LOSS'
    | 'ADJUST_IN'
    | 'ADJUST_OUT'
    | 'REVERSAL';
  qty: Milli;
  unit_cost: Cents;
  source_type: string;
  source_no: string;
  party_name: string;
  user_code: string;
}

export type CustomerGroup = 'RETAIL' | 'MECHANIC' | 'TRADE' | 'OTHER';

export interface Customer {
  id: number;
  code: string;
  name: string;
  address1: string;
  address2: string;
  address3: string;
  city: string;
  mobile: string;
  phone: string;
  group: CustomerGroup;
  credit_limit: Cents;
  credit_days: number;
  on_hold: boolean;
  balance: Cents;
  overdue: Cents;
  is_active: boolean;
  row_version: number;
  tax_status: TaxStatus;
  tax_no: string;
}

export interface CustomersSearchRequest {
  query: string;
  limit?: number;
  group?: CustomerGroup;
}

export interface Supplier {
  id: number;
  code: string;
  name: string;
  city: string;
  mobile: string;
  terms_days: number;
  balance: Cents;
  is_active: boolean;
  tax_status: TaxStatus;
  tax_no: string;
  /** The rest of the master record, for the edit form. Absent in the prototype's demo data. */
  details?: SupplierDetails;
}

export interface SupplierDetails {
  address1: string;
  address2: string;
  address3: string;
  contact_person: string;
  phone: string;
  email: string;
  bank_name: string;
  bank_account_no: string;
  notes: string;
  row_version: number;
}

export interface SuppliersSearchRequest {
  query: string;
  limit?: number;
}

/** Pick-list contents: active entries only, and no models of an inactive brand (F03-BR-006). */
export interface RefData {
  makes: { id: number; name: string }[];
  categories: { id: number; code: string; name: string }[];
  vehicle_brands: { id: number; name: string }[];
  vehicle_models: {
    id: number;
    brand_id: number;
    brand: string;
    model: string;
    kind: 'MOTORCYCLE' | 'THREE_WHEELER';
  }[];
  banks: string[];
  units: { code: string; name: string; allows_decimals: boolean }[];
}

/** F10-FR-001: mutable customer fields (the code is not editable in the prototype). */
export interface CustomersUpdateRequest {
  id: number;
  name: string;
  address1?: string;
  address2?: string;
  address3?: string;
  city?: string;
  mobile?: string;
  phone?: string;
  group?: CustomerGroup;
  credit_limit?: Cents;
  credit_days?: number;
  on_hold?: boolean;
  tax_status?: TaxStatus;
  tax_no?: string;
  row_version?: number;
}

/** F10-FR-001 quick create: the code is auto-generated from the name's first letter. */
export interface CustomersCreateRequest {
  name: string;
  address1?: string;
  address2?: string;
  address3?: string;
  city?: string;
  mobile?: string;
  phone?: string;
  group?: CustomerGroup;
  tax_status?: TaxStatus;
  tax_no?: string;
}

/** F15-FR-001; the prototype picker only needs code, name and garage. */
export interface Mechanic {
  id: number;
  code: string;
  name: string;
  garage_name: string;
  mobile: string;
  commission_bp: Bp;
  is_active: boolean;
  scheme_id?: number | null;
  row_version?: number;
}

/** A new mechanic (F15-FR-001). A commission scheme is not chosen here. */
export interface MechanicCreateInput {
  client_request_id: string;
  code: string;
  name: string;
  garage_name?: string;
  mobile?: string;
  scheme_id?: number;
}

/** The reference lists that have maintenance screens (F03-FR-008). */
export type RefListKind =
  'CATEGORY' | 'MAKE' | 'VEHICLE_BRAND' | 'VEHICLE_MODEL' | 'COUNTRY' | 'UNIT' | 'BANK';

/** One list entry, inactive ones included, as the maintenance screens show it. */
export interface RefListEntry {
  kind: RefListKind;
  /** `0` for a unit, which is keyed by `code`. */
  id: number;
  /** Units and banks. */
  code: string | null;
  /** Units. */
  allows_decimal: boolean | null;
  name: string;
  is_active: boolean;
  parent_id: number | null;
  default_margin_bp: Bp | null;
  short_code: string | null;
  brand_id: number | null;
  brand_name: string | null;
  vehicle_type: 'M' | 'T' | null;
  row_version: number;
}

/** The editable fields. Only the fields the list has are sent. */
export interface RefFields {
  name: string;
  code?: string;
  allows_decimal?: boolean;
  parent_id?: number;
  default_margin_bp?: Bp;
  short_code?: string;
  brand_id?: number;
  vehicle_type?: 'M' | 'T';
}

export interface RefEntryKey {
  kind: RefListKind;
  id: number;
  /** Units only. */
  code?: string;
}

export interface RefUsage {
  total: number;
  by_entity: { entity: string; count: number }[];
}

export interface RefMergeResult {
  moved: RefUsage;
  duplicate_fitments_removed: number;
  target: RefListEntry;
}
