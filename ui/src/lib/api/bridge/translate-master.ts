// Pure translations for F04 (items), F10 (customers), F12 (suppliers), F15 (mechanics) and the
// reference lists. Names the UI sends are resolved to ids by the route before these run.
//
// Balances: the backend returns balances as 0 until the AR/AP ledgers land (M5), and
// `ledger`/`open_items` as empty placeholders. The translations keep that: zero and empty.
import type { BackendRequest, BackendResponse } from './backend';
import type { RefEntry } from '../generated/RefEntry';
import type {
  Customer,
  CustomersCreateRequest,
  CustomersUpdateRequest,
  FitmentInput,
  Item,
  ItemsSearchRequest,
  RefListEntry,
  RefListKind,
  Mechanic,
  RefData,
  Supplier,
  TaxStatus,
} from '../contract/master';
import type {
  ItemCard,
  ItemPriceChange,
  ItemsCreateRequest,
  ItemsUpdateRequest,
} from '../contract/inventory';
import type {
  ArEntry,
  ArOpenItem,
  CardItem,
  CommissionEntry,
  CommissionPaymentView,
  CommissionTierSettlementView,
  CustomerCard,
  MechanicCard,
  MechanicSummary,
  SupplierCard,
} from '../contract';
import type { EquivalentHit, ItemSearchHit } from '../contract/master';

type BItem = BackendResponse<'items_get'>;
type BItemCard = BackendResponse<'items_card'>;
type BHit = BackendResponse<'items_search'>['hits'][number];
type BCustomer = BackendResponse<'customers_get'>;
type BCustomerCard = BackendResponse<'customers_card'>;
type BSupplier = BackendResponse<'suppliers_get'>;
type BSupplierCard = BackendResponse<'suppliers_card'>;
type BCardItem = BackendResponse<'customers_card'>['items_bought'][number];
type BMechanic = BackendResponse<'mechanics_get'>;
type BMechanicCard = BackendResponse<'mechanics_card'>;
type BStatement = BackendResponse<'commission_statement'>;
type BPayment = BackendResponse<'commission_payment_post'>;
type BSettlement = BackendResponse<'commission_tier_settle'>;

type BFitment = NonNullable<BackendRequest<'items_update'>['fitments']>[number];

/** A model is sent without its brand: the backend fills it in, so a stale brand cannot mismatch. */
function fitmentToBackend(f: FitmentInput): BFitment {
  if (f.is_universal) return { is_universal: true };
  if (f.model_id !== null) return { vehicle_model_id: f.model_id, is_universal: false };
  return f.brand_id === null
    ? { is_universal: false }
    : { vehicle_brand_id: f.brand_id, is_universal: false };
}

export function refEntryFromBackend(e: RefEntry): RefListEntry {
  return {
    kind: e.kind as RefListKind,
    id: e.id ?? 0,
    code: e.code,
    allows_decimal: e.allows_decimal,
    name: e.name,
    is_active: e.is_active,
    parent_id: e.parent_id,
    default_margin_bp: e.default_margin_bp,
    short_code: e.short_code,
    brand_id: e.brand_id,
    brand_name: e.brand_name,
    vehicle_type: e.vehicle_type,
    row_version: e.row_version ?? 0,
  };
}

export function itemFromBackend(i: BItem, unitAllowsDecimals: boolean): Item {
  return {
    id: i.id,
    code: i.code,
    part_no: i.part_no ?? '',
    description: i.description,
    make_id: i.make_id,
    make: i.make_name ?? '',
    category_id: i.category_id,
    category: i.category_name ?? '',
    unit: i.unit,
    unit_allows_decimals: unitAllowsDecimals,
    is_stock: i.is_stock,
    bin_location: i.bin_location ?? '',
    selling_price: i.selling_price,
    min_price: i.min_price,
    // Cost fields are null without `items.view_cost` (F04-FR-009). The UI type is not nullable;
    // the card hides cost through `can_see_cost` (see itemCardFromBackend), so these read as 0 there.
    last_cost: i.last_cost ?? 0,
    margin_bp: i.margin_bp ?? 0,
    last_supplier_discount_bp: i.last_supplier_discount_bp ?? 0,
    reorder_level: i.reorder_level,
    reorder_qty: i.reorder_qty,
    preferred_supplier_id: i.preferred_supplier_id,
    tax_code_id: i.tax_code_id ?? null,
    barcodes: i.barcodes,
    fitments: i.fitments.map((f) => ({
      brand_id: f.vehicle_brand_id,
      model_id: f.vehicle_model_id,
      brand: f.vehicle_brand_name ?? '',
      model: f.vehicle_model_name,
      is_universal: f.is_universal,
    })),
    // The backend item has no equivalent list; equivalents come from search hits (see below).
    equivalent_ids: [],
    is_active: i.is_active,
    row_version: i.row_version,
  };
}

/**
 * A search hit. `equivalentItems` holds the full item for each equivalent id (the search row
 * has no price or bin), fetched by the route. An equivalent with no entry is left out.
 */
export function searchHitFromBackend(h: BHit, equivalentItems: Map<number, BItem>): ItemSearchHit {
  const hit: ItemSearchHit = {
    id: h.id,
    code: h.code,
    description: h.description,
    make: h.make ?? '',
    vehicles: h.vehicles ?? '',
    bin_location: h.bin_location ?? '',
    on_hand: h.on_hand,
    selling_price: h.selling_price,
    equivalents: h.equivalents.flatMap((e): EquivalentHit[] => {
      const full = equivalentItems.get(e.id);
      if (!full) return [];
      return [
        {
          id: e.id,
          code: e.code,
          description: e.description,
          on_hand: e.on_hand,
          selling_price: full.selling_price,
          bin_location: full.bin_location ?? '',
        },
      ];
    }),
  };
  if (h.last_cost !== null) hit.last_cost = h.last_cost;
  return hit;
}

export function itemCardFromBackend(c: BItemCard, unitAllowsDecimals: boolean): ItemCard {
  const priceHistory: ItemPriceChange[] = c.price_history.map((p) => ({
    changed_at: p.changed_at,
    changed_by: p.changed_by,
    field: p.field,
    old_value: p.old_value,
    new_value: p.new_value,
    source: p.source,
  }));
  const card: ItemCard = {
    item: itemFromBackend(c.item, unitAllowsDecimals),
    on_hand: c.on_hand,
    avg_monthly_sales: 0,
    last_purchases: [],
    last_sales: [],
    price_history: priceHistory,
    // Cost is hidden without `items.view_cost`; the backend then leaves fifo_value null.
    can_see_cost: c.fifo_value !== null,
  };
  if (c.fifo_value !== null) card.fifo_value = c.fifo_value;
  return card;
}

/** `items_create`: a blank code lets the server suggest one. */
export function itemCreateToBackend(req: ItemsCreateRequest): BackendRequest<'items_create'> {
  const out: BackendRequest<'items_create'> = {
    client_request_id: req.client_request_id,
    description: req.description,
    category_id: req.category_id,
    unit: req.unit,
    is_stock: req.is_stock ?? true,
    fitments: (req.fitments ?? []).map(fitmentToBackend),
    acknowledged_warnings: [],
  };
  if (req.code.trim() !== '') out.code = req.code.trim();
  if (req.make_id !== undefined && req.make_id !== null) out.make_id = req.make_id;
  if (req.part_no) out.part_no = req.part_no;
  if (req.bin_location) out.bin_location = req.bin_location;
  if (req.selling_price !== undefined) out.selling_price = req.selling_price;
  if (req.min_price !== undefined && req.min_price !== null) out.min_price = req.min_price;
  if (req.reorder_level !== undefined) out.reorder_level = req.reorder_level;
  if (req.reorder_qty !== undefined) out.reorder_qty = req.reorder_qty;
  if (req.preferred_supplier_id !== undefined && req.preferred_supplier_id !== null) {
    out.preferred_supplier_id = req.preferred_supplier_id;
  }
  if (req.tax_code_id !== undefined && req.tax_code_id !== null) {
    out.tax_code_id = req.tax_code_id;
  }
  return out;
}

/**
 * `items_update` (master fields, prices and vehicles). `make_id: null` clears the make.
 * `min_price` and `preferred_supplier_id` cannot be cleared through this contract (null means
 * "no change" here), so a null from the UI is left out. `is_active` is not part of the update
 * request; the route sends `items_deactivate` for it.
 */
export function itemUpdateToBackend(req: ItemsUpdateRequest): BackendRequest<'items_update'> {
  const out: BackendRequest<'items_update'> = {
    id: req.id,
    clear_make: req.make_id === null,
    acknowledged_warnings: [],
  };
  if (req.code !== undefined) out.code = req.code;
  if (req.description !== undefined) out.description = req.description;
  if (req.category_id !== undefined) out.category_id = req.category_id;
  if (req.make_id !== undefined && req.make_id !== null) out.make_id = req.make_id;
  if (req.fitments !== undefined) out.fitments = req.fitments.map(fitmentToBackend);
  if (req.unit !== undefined) out.unit = req.unit;
  if (req.part_no !== undefined) out.part_no = req.part_no;
  if (req.is_stock !== undefined) out.is_stock = req.is_stock;
  if (req.bin_location !== undefined) out.bin_location = req.bin_location;
  if (req.selling_price !== undefined) out.selling_price = req.selling_price;
  if (req.min_price !== undefined && req.min_price !== null) out.min_price = req.min_price;
  if (req.reorder_level !== undefined) out.reorder_level = req.reorder_level;
  if (req.reorder_qty !== undefined) out.reorder_qty = req.reorder_qty;
  if (req.preferred_supplier_id !== undefined && req.preferred_supplier_id !== null) {
    out.preferred_supplier_id = req.preferred_supplier_id;
  }
  if (req.tax_code_id !== undefined && req.tax_code_id !== null) {
    out.tax_code_id = req.tax_code_id;
  }
  if (req.row_version !== undefined) out.row_version = req.row_version;
  return out;
}

/** `items_search`: filters are ids, so two brands sharing a model name do not mix. */
export function itemsSearchToBackend(req: ItemsSearchRequest): BackendRequest<'items_search'> {
  const out: BackendRequest<'items_search'> = { include_inactive: false };
  if (req.query.trim() !== '') out.query = req.query.trim();
  if (req.in_stock_only !== undefined) out.in_stock_only = req.in_stock_only;
  if (req.limit !== undefined) out.limit = req.limit;
  if (req.category_id !== undefined) out.category_id = req.category_id;
  if (req.make_id !== undefined) out.make_id = req.make_id;
  if (req.vehicle_model_id !== undefined) out.vehicle_model_id = req.vehicle_model_id;
  if (req.vehicle_brand_id !== undefined) out.vehicle_brand_id = req.vehicle_brand_id;
  return out;
}

export function customerFromBackend(c: BCustomer | BCustomerCard['customer']): Customer {
  return {
    id: c.id,
    code: c.code,
    name: c.name,
    address1: c.address1 ?? '',
    address2: c.address2 ?? '',
    address3: c.address3 ?? '',
    city: c.city ?? '',
    mobile: c.mobile ?? '',
    phone: c.phone ?? '',
    group: c.group,
    credit_limit: c.credit_limit,
    credit_days: c.credit_days ?? 0,
    on_hold: c.on_hold,
    balance: 0,
    overdue: 0,
    is_active: c.is_active,
    row_version: c.row_version,
    tax_status: taxStatusFrom(c.tax_status),
    tax_no: c.tax_no ?? '',
  };
}

/**
 * The backend's tax status as the UI type (F17-FR-004). An unknown value reads as unregistered, the
 * default the backend stores for a party with no status.
 */
export function taxStatusFrom(status: string): TaxStatus {
  return status === 'REGISTERED' || status === 'EXEMPT' ? status : 'UNREGISTERED';
}

/** A card item as the screen reads it (F10-FR-004, F12-FR-002). */
export function cardItemFromBackend(i: BCardItem): CardItem {
  return {
    item_id: i.item_id,
    code: i.item_code,
    description: i.description,
    qty: i.qty,
    last_unit_price: i.last_unit_price,
    last_date: i.last_date,
    times: i.times,
  };
}

/**
 * The customer card: the backend's figures (balance, overdue, credit available, the last invoice and
 * receipt, the cheques held and the items bought). The open items and the ledger come from the
 * receivables reads, which carry the document types the screen shows (see routes.ts).
 */
export function customerCardFromBackend(
  c: BCustomerCard,
  parts: { openItems: ArOpenItem[]; ledger: ArEntry[] },
): CustomerCard {
  return {
    customer: { ...customerFromBackend(c.customer), balance: c.balance, overdue: c.overdue },
    credit_available: c.credit_available,
    open_total: c.balance,
    overdue_total: c.overdue,
    as_of: c.as_of,
    open_items: parts.openItems,
    ledger: parts.ledger,
    last_invoice: c.last_invoice
      ? {
          id: c.last_invoice.id,
          number: c.last_invoice.number,
          business_date: c.last_invoice.business_date,
          net_total: c.last_invoice.total,
        }
      : null,
    last_receipt: c.last_receipt
      ? {
          id: c.last_receipt.id,
          number: c.last_receipt.number,
          business_date: c.last_receipt.business_date,
          total: c.last_receipt.total,
        }
      : null,
    cheques_held: c.cheques_held.map((h) => ({
      id: h.id,
      cheque_no: h.cheque_no,
      bank_name: h.bank_name,
      cheque_date: h.cheque_date,
      amount: h.amount,
      status: h.status,
    })),
    cheques_held_total: c.cheques_held_total,
    items_bought: c.items_bought.map(cardItemFromBackend),
  };
}

export function customerCreateToBackend(
  req: CustomersCreateRequest,
  newId: () => string,
): BackendRequest<'customers_create'> {
  const out: BackendRequest<'customers_create'> = {
    client_request_id: newId(),
    name: req.name,
    acknowledged_warnings: [],
  };
  if (req.address1 !== undefined) out.address1 = req.address1;
  if (req.address2 !== undefined) out.address2 = req.address2;
  if (req.address3 !== undefined) out.address3 = req.address3;
  if (req.city !== undefined) out.city = req.city;
  if (req.mobile !== undefined) out.mobile = req.mobile;
  if (req.phone !== undefined) out.phone = req.phone;
  if (req.group !== undefined) out.group = req.group;
  if (req.tax_status !== undefined) out.tax_status = req.tax_status;
  if (req.tax_no !== undefined) out.tax_no = req.tax_no;
  return out;
}

export function customerUpdateToBackend(
  req: CustomersUpdateRequest,
): BackendRequest<'customers_update'> {
  const out: BackendRequest<'customers_update'> = { id: req.id, acknowledged_warnings: [] };
  if (req.name !== undefined) out.name = req.name;
  if (req.address1 !== undefined) out.address1 = req.address1;
  if (req.address2 !== undefined) out.address2 = req.address2;
  if (req.address3 !== undefined) out.address3 = req.address3;
  if (req.city !== undefined) out.city = req.city;
  if (req.mobile !== undefined) out.mobile = req.mobile;
  if (req.phone !== undefined) out.phone = req.phone;
  if (req.group !== undefined) out.group = req.group;
  if (req.credit_limit !== undefined) out.credit_limit = req.credit_limit;
  if (req.credit_days !== undefined) out.credit_days = req.credit_days;
  if (req.on_hold !== undefined) out.on_hold = req.on_hold;
  if (req.tax_status !== undefined) out.tax_status = req.tax_status;
  if (req.tax_no !== undefined) out.tax_no = req.tax_no;
  if (req.row_version !== undefined) out.row_version = req.row_version;
  return out;
}

export function supplierFromBackend(s: BSupplier): Supplier {
  return {
    id: s.id,
    code: s.code,
    name: s.name,
    city: s.city ?? '',
    mobile: s.mobile ?? '',
    terms_days: s.terms_days,
    // The master record has no balance: the card and the list fill it from the payables reads.
    balance: 0,
    is_active: s.is_active,
    tax_status: taxStatusFrom(s.tax_status),
    tax_no: s.tax_no ?? '',
    details: {
      address1: s.address1 ?? '',
      address2: s.address2 ?? '',
      address3: s.address3 ?? '',
      contact_person: s.contact_person ?? '',
      phone: s.phone ?? '',
      email: s.email ?? '',
      bank_name: s.bank_name ?? '',
      bank_account_no: s.bank_account_no ?? '',
      notes: s.notes ?? '',
      row_version: s.row_version,
    },
  };
}

/**
 * The supplier card's master and balance figures, the last payment and the items supplied. The open
 * items, the ledger, the overdue total and the last GRN come from the payables reads (routes.ts).
 */
export function supplierCardFromBackend(c: BSupplierCard): SupplierCard {
  return {
    supplier: { ...supplierFromBackend(c.supplier), balance: c.balance },
    open_total: c.balance,
    overdue_total: c.overdue,
    open_items: [],
    ledger: [],
    last_grn: null,
    last_payment: c.last_payment
      ? {
          id: c.last_payment.id,
          number: c.last_payment.number,
          business_date: c.last_payment.business_date,
          total: c.last_payment.total,
        }
      : null,
    items_supplied: c.items_supplied.map(cardItemFromBackend),
  };
}

export function mechanicFromBackend(m: BMechanic): Mechanic {
  return {
    id: m.id,
    code: m.code,
    name: m.name,
    garage_name: m.garage_name ?? '',
    mobile: m.mobile ?? '',
    commission_bp: m.commission_rate_bp,
    is_active: m.is_active,
    scheme_id: m.scheme_id,
    row_version: m.row_version,
  };
}

/**
 * The card: the backend card's figures, and the entries from the commission statement (the backend
 * card does not list them). The period is not sent by the screen, so it is left empty.
 */
export function mechanicCardFromBackend(c: BMechanicCard, statement: BStatement): MechanicCard {
  return {
    mechanic: mechanicFromBackend(c.mechanic),
    period_from: '',
    period_to: '',
    attributed_sales: c.attributed_sales,
    commission_earned: c.commission_earned,
    commission_paid: c.commission_paid,
    balance_due: c.balance_due,
    entries: statement.lines
      .map((line) => commissionEntryFromBackend(line.entry))
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id),
  };
}

function commissionEntryFromBackend(e: BStatement['lines'][number]['entry']): CommissionEntry {
  return {
    id: e.id,
    mechanic_id: e.mechanic_id,
    business_date: e.business_date,
    source_type: e.source_type,
    source_no: e.doc_no,
    description: e.tier_month ?? '',
    base_amount: e.base_amount,
    amount: e.amount,
    status: e.status as CommissionEntry['status'],
    payment_id: e.payment_id,
    kind: e.kind,
    tier_month: e.tier_month,
  };
}

/** A payment or a reversal of one, as the screen shows it. */
export function paymentFromBackend(p: BPayment): CommissionPaymentView {
  return {
    id: p.id,
    number: p.number,
    business_date: p.business_date,
    amount: p.amount,
    method: p.method as CommissionPaymentView['method'],
    reversed: p.reversal !== null,
    reversal_reason: p.reversal?.reason ?? null,
  };
}

export function settlementFromBackend(s: BSettlement): CommissionTierSettlementView {
  return {
    mechanic_id: s.mechanic_id,
    month: s.month,
    sales_base: s.sales_base,
    commission: s.commission,
    provisional: s.provisional,
    adjustment: s.adjustment,
  };
}

export function mechanicSummaryFromCard(c: BMechanicCard): MechanicSummary {
  return {
    mechanic: mechanicFromBackend(c.mechanic),
    commission_earned: c.commission_earned,
    commission_paid: c.commission_paid,
    balance_due: c.balance_due,
  };
}

/** The UI `RefData` built from one list per kind (`refdata_list` returns one kind per call). */
export function refDataFromEntries(lists: {
  makes: RefEntry[];
  categories: RefEntry[];
  vehicleBrands: RefEntry[];
  vehicleModels: RefEntry[];
  banks: RefEntry[];
  units: RefEntry[];
}): RefData {
  const active = (list: RefEntry[]) => list.filter((e) => e.is_active);
  return {
    makes: active(lists.makes).map((e) => ({ id: e.id ?? 0, name: e.name })),
    categories: active(lists.categories).map((e) => ({
      id: e.id ?? 0,
      code: e.short_code ?? e.name,
      name: e.name,
    })),
    vehicle_brands: active(lists.vehicleBrands).map((e) => ({ id: e.id ?? 0, name: e.name })),
    vehicle_models: active(lists.vehicleModels)
      // Models of a deactivated brand are hidden with it (F03-BR-006).
      .filter((e) => active(lists.vehicleBrands).some((b) => b.id === e.brand_id))
      .map((e) => ({
        id: e.id ?? 0,
        brand_id: e.brand_id ?? 0,
        brand: e.brand_name ?? '',
        model: e.name,
        kind: e.vehicle_type === 'T' ? 'THREE_WHEELER' : 'MOTORCYCLE',
      })),
    banks: active(lists.banks).map((e) => e.name),
    units: active(lists.units).map((e) => ({
      code: e.code ?? e.name,
      name: e.name,
      allows_decimals: e.allows_decimal ?? false,
    })),
  };
}

export type { BItem };
