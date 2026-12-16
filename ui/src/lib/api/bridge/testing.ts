// Test helpers for the bridge: a fake backend (records every call, answers from handlers) and
// fixtures typed to the generated backend DTOs. A DTO change makes these fail to compile.
import type { Customer } from '../generated/Customer';
import type { CustomerCard } from '../generated/CustomerCard';
import type { Item } from '../generated/Item';
import type { ItemCard } from '../generated/ItemCard';
import type { Mechanic } from '../generated/Mechanic';
import type { MechanicCard } from '../generated/MechanicCard';
import type { CommissionEntry } from '../generated/CommissionEntry';
import type { CommissionPayment } from '../generated/CommissionPayment';
import type { CommissionStatement } from '../generated/CommissionStatement';
import type { CommissionTierSettlement } from '../generated/CommissionTierSettlement';
import type { RefEntry } from '../generated/RefEntry';
import type { Role } from '../generated/Role';
import type { Session } from '../generated/Session';
import type { Supplier } from '../generated/Supplier';
import type { SupplierCard } from '../generated/SupplierCard';
import type { User } from '../generated/User';
import type { SettingDef } from '../generated/SettingDef';
import type { NumberSeries } from '../generated/NumberSeries';
import type { PrinterProfile } from '../generated/PrinterProfile';
import type { AuditEntry } from '../generated/AuditEntry';
import type { CompanyProfile } from '../generated/CompanyProfile';
import type { ItemSearchHit } from '../generated/ItemSearchHit';
import type { ItemEquivalent } from '../generated/ItemEquivalent';
import type { GrnDetail } from '../generated/GrnDetail';
import type { GrnLineDetail } from '../generated/GrnLineDetail';
import type { GrnTotals } from '../generated/GrnTotals';
import type { GrnSummary } from '../generated/GrnSummary';
import type { GrnExtraCostDetail } from '../generated/GrnExtraCostDetail';
import type { StockHistory } from '../generated/StockHistory';
import type { StockHistoryLine } from '../generated/StockHistoryLine';
import type { StockValuation } from '../generated/StockValuation';
import type { ValuationItem } from '../generated/ValuationItem';
import type { Warning } from '../generated/Warning';
import type { SalesInvoiceDetail } from '../generated/SalesInvoiceDetail';
import type { SalesLineDetail } from '../generated/SalesLineDetail';
import type { SalesTenderDetail } from '../generated/SalesTenderDetail';
import type { SalesTotals } from '../generated/SalesTotals';
import type { SalesInvoiceSummary } from '../generated/SalesInvoiceSummary';
import type { SalesReturnDetail } from '../generated/SalesReturnDetail';
import type { SalesReturnLineDetail } from '../generated/SalesReturnLineDetail';
import type { SalesReturnSummary } from '../generated/SalesReturnSummary';
import type { ReceiptDetail } from '../generated/ReceiptDetail';
import type { ReceiptTenderDetail } from '../generated/ReceiptTenderDetail';
import type { ReceiptAllocationDetail } from '../generated/ReceiptAllocationDetail';
import type { ArItem } from '../generated/ArItem';
import type { ArLedgerLine } from '../generated/ArLedgerLine';
import type { AgeingRow } from '../generated/AgeingRow';
import type { ChequeRow } from '../generated/ChequeRow';
import type { ChequeDetail } from '../generated/ChequeDetail';
import type { Transport } from '../transport';
import { ApiFault } from '../transport';
import type { BackendCommand, BackendRequest, BackendResponse } from './backend';

type Handler = (req: never) => unknown;

/**
 * A backend stand-in. Each command the test expects has a handler; any other command throws, so
 * a stray call fails the test. Every call is recorded in `calls`.
 */
export class FakeBackend implements Transport {
  readonly calls: { cmd: string; req: unknown }[] = [];
  private readonly handlers = new Map<string, Handler>();

  on<K extends BackendCommand>(
    cmd: K,
    handler: (req: BackendRequest<K>) => BackendResponse<K> | Promise<BackendResponse<K>>,
  ): this {
    this.handlers.set(cmd, handler as Handler);
    return this;
  }

  async call<Req, Res>(cmd: string, req: Req): Promise<Res> {
    this.calls.push({ cmd, req });
    const handler = this.handlers.get(cmd);
    if (!handler) throw new Error(`FakeBackend: unexpected backend call ${cmd}`);
    return (await (handler as (r: Req) => unknown)(req)) as Res;
  }

  /** Command names in the order they were sent. */
  sent(): string[] {
    return this.calls.map((c) => c.cmd);
  }

  count(cmd: string): number {
    return this.calls.filter((c) => c.cmd === cmd).length;
  }

  requestsFor(cmd: string): unknown[] {
    return this.calls.filter((c) => c.cmd === cmd).map((c) => c.req);
  }
}

/** A backend `ApiError` rejection, as the real transports throw it. */
export function backendError(
  code: ApiFault['code'],
  message: string,
  details?: Record<string, unknown>,
): ApiFault {
  return new ApiFault(details ? { code, message, details } : { code, message });
}

// ── Fixtures (typed to the generated backend DTOs) ─────────────────────────────

export function backendSession(over: Partial<Session> = {}): Session {
  return {
    token: 'tok-1',
    user: { id: 1, code: 'OWNER', full_name: 'Shop Owner', roles: ['OWNER'] },
    permissions: ['items.view', 'customers.view'],
    business_date: '2026-12-16',
    idle_minutes: 30,
    settings: { 'shop.name': 'Buddhika Motors' },
    ...over,
  };
}

export function backendUser(over: Partial<User> = {}): User {
  return {
    id: 2,
    code: 'CASH1',
    full_name: 'Counter Cashier',
    role_codes: ['CASHIER'],
    is_active: true,
    has_pin: false,
    locked_until: null,
    last_login_at: null,
    default_printer_profile_id: null,
    row_version: 1,
    ...over,
  };
}

export function backendRole(over: Partial<Role> = {}): Role {
  return {
    id: 3,
    code: 'CASHIER',
    name: 'Cashier',
    is_system: true,
    permissions: ['sales.post'],
    allows_pin: true,
    idle_minutes: 15,
    backdate_days: 0,
    is_active: true,
    row_version: 1,
    ...over,
  };
}

export function backendCompany(over: Partial<CompanyProfile> = {}): CompanyProfile {
  return {
    business_name: 'Buddhika Motors',
    proprietor: 'B. Perera',
    address1: '12 Main Street',
    address2: 'Kandy',
    address3: '',
    phone1: '0812222222',
    phone2: '',
    email: 'shop@example.test',
    registration_no: 'REG-1',
    tax_registration_no: '',
    tagline: '',
    document_footer: 'Thank you',
    row_version: 3,
    ...over,
  };
}

export function backendSetting(over: Partial<SettingDef> = {}): SettingDef {
  return {
    key: 'sales.round_to',
    module: 'sales',
    type: 'enum',
    value: 'NONE',
    default: 'NONE',
    options: ['NONE', 'NEAREST_RUPEE'],
    description_key: 'sales_round_to.description',
    owner_only: false,
    ...over,
  };
}

export function backendSeries(over: Partial<NumberSeries> = {}): NumberSeries {
  return {
    doc_type: 'SALES_INVOICE',
    prefix: 'INV',
    next_number: 42,
    padding: 5,
    yearly_reset: false,
    last_used: 41,
    preview: 'INV00042',
    row_version: 2,
    ...over,
  };
}

export function backendPrinter(over: Partial<PrinterProfile> = {}): PrinterProfile {
  return {
    id: 7,
    name: 'Counter dot matrix',
    kind: 'DOT_MATRIX',
    os_printer_name: 'EPSON LX-350',
    columns: 80,
    lines_per_page: 66,
    condensed: false,
    cut_paper: false,
    drawer_kick: false,
    is_default: true,
    is_active: true,
    ...over,
  };
}

export function backendAuditEntry(over: Partial<AuditEntry> = {}): AuditEntry {
  return {
    id: 90,
    at: '2026-12-16T09:00:00Z',
    user_code: 'OWNER',
    approver_code: null,
    action: 'items.update',
    entity: 'item',
    entity_id: 5,
    entity_code: 'ITM-5',
    detail: 'Price changed',
    diff_json: null,
    client: null,
    ...over,
  };
}

export function backendRef(over: Partial<RefEntry> = {}): RefEntry {
  return {
    kind: 'MAKE',
    id: 1,
    code: null,
    name: 'Bajaj',
    is_active: true,
    parent_id: null,
    default_margin_bp: null,
    short_code: null,
    brand_id: null,
    brand_name: null,
    vehicle_type: null,
    allows_decimal: null,
    row_version: 1,
    ...over,
  };
}

export function backendItem(over: Partial<Item> = {}): Item {
  return {
    id: 5,
    code: 'BRK-0005',
    part_no: 'BP-22',
    description: 'Brake pad, front',
    make_id: 1,
    make_name: 'Bajaj',
    category_id: 4,
    category_name: 'Brakes',
    country_id: null,
    tax_code_id: undefined,
    unit: 'Nos',
    is_stock: true,
    bin_location: 'A-3',
    selling_price: 45000,
    min_price: 40000,
    last_cost: 30000,
    last_supplier_discount_bp: 500,
    margin_bp: 2500,
    preferred_supplier_id: 9,
    reorder_level: 2000,
    reorder_qty: 5000,
    notes: null,
    is_sundry: false,
    is_active: true,
    row_version: 4,
    barcodes: ['8901234567890'],
    fitments: [
      {
        vehicle_brand_id: 2,
        vehicle_brand_name: 'Honda',
        vehicle_model_id: null,
        vehicle_model_name: null,
        is_universal: true,
      },
    ],
    ...over,
  };
}

export function backendItemCard(over: Partial<ItemCard> = {}): ItemCard {
  return {
    item: backendItem(),
    on_hand: 3000,
    fifo_value: 90000,
    price_history: [
      {
        id: 1,
        field: 'selling_price',
        old_value: 42000,
        new_value: 45000,
        changed_at: '2026-12-01T08:00:00Z',
        changed_by: 'OWNER',
        source: 'items_update',
      },
    ],
    ...over,
  };
}

export function backendItemEquivalent(over: Partial<ItemEquivalent> = {}): ItemEquivalent {
  return { id: 6, code: 'BRK-0006', description: 'Brake pad, front (alt)', on_hand: 1000, ...over };
}

export function backendSearchHit(over: Partial<ItemSearchHit> = {}): ItemSearchHit {
  return {
    id: 5,
    code: 'BRK-0005',
    part_no: 'BP-22',
    description: 'Brake pad, front',
    make: 'Bajaj',
    category: 'Brakes',
    vehicles: 'Pulsar 150',
    bin_location: 'A-3',
    on_hand: 3000,
    selling_price: 45000,
    last_cost: null,
    equivalents: [],
    ...over,
  };
}

export function backendCustomer(over: Partial<Customer> = {}): Customer {
  return {
    id: 11,
    code: 'A0011',
    name: 'Nimal Fernando',
    address1: null,
    address2: null,
    address3: null,
    city: 'Kandy',
    contact_person: null,
    mobile: '0771234567',
    phone: null,
    email: null,
    nic_br_no: null,
    group: 'MECHANIC',
    credit_limit: 500000,
    credit_days: 30,
    on_hold: false,
    notes: null,
    is_active: true,
    row_version: 2,
    tax_status: 'UNREGISTERED',
    ...over,
  };
}

export function backendCustomerCard(over: Partial<CustomerCard> = {}): CustomerCard {
  return {
    customer: backendCustomer(),
    balance: 12000,
    overdue: 0,
    credit_available: 488000,
    as_of: '2026-12-17',
    open_items: [],
    ledger: [],
    last_invoice: null,
    last_receipt: null,
    cheques_held: [],
    cheques_held_total: 0,
    items_bought: [],
    ...over,
  };
}

export function backendSupplier(over: Partial<Supplier> = {}): Supplier {
  return {
    id: 9,
    code: 'SUP-009',
    name: 'Lanka Spares',
    short_name: 'LS',
    address1: null,
    address2: null,
    address3: null,
    city: 'Colombo',
    contact_person: null,
    mobile: null,
    phone: null,
    email: null,
    terms_days: 30,
    bank_name: null,
    bank_account_no: null,
    notes: null,
    is_active: true,
    row_version: 1,
    tax_status: 'UNREGISTERED',
    ...over,
  };
}

export function backendSupplierCard(over: Partial<SupplierCard> = {}): SupplierCard {
  return {
    supplier: backendSupplier(),
    balance: 0,
    overdue: 0,
    as_of: '2026-12-17',
    open_items: [],
    ledger: [],
    last_grn: null,
    last_payment: null,
    items_supplied: [],
    ...over,
  };
}

export function backendMechanic(over: Partial<Mechanic> = {}): Mechanic {
  return {
    id: 21,
    code: 'MEC-021',
    name: 'Sunil Mechanic',
    garage_name: null,
    area: 'Peradeniya',
    mobile: null,
    nic: null,
    scheme_id: 1,
    commission_rate_bp: 500,
    customer_id: null,
    notes: null,
    is_active: true,
    row_version: 1,
    ...over,
  };
}

export function backendMechanicCard(over: Partial<MechanicCard> = {}): MechanicCard {
  return {
    mechanic: backendMechanic(),
    attributed_sales: 0,
    commission_earned: 0,
    commission_paid: 0,
    balance_due: 0,
    ...over,
  };
}

export function backendGrnTotals(over: Partial<GrnTotals> = {}): GrnTotals {
  return {
    gross: 30000,
    discount_total: 3000,
    net_total: 27000,
    extra_cost_total: 0,
    tax_total: 0,
    grand_total: 27000,
    invoice_difference: null,
    ...over,
  };
}

export function backendGrnLine(over: Partial<GrnLineDetail> = {}): GrnLineDetail {
  return {
    id: 101,
    line_no: 1,
    item_id: 5,
    item_code: 'BRK-001',
    item_description: 'Brake pad',
    unit: 'Nos',
    qty: 2000,
    supplier_price: 15000,
    discount_bp: 1000,
    margin_bp: 2500,
    previous_selling_price: 20000,
    selling_price: 22000,
    price_change_bp: 1000,
    update_price: false,
    label_qty: 2,
    unit_cost: 13500,
    landed_unit_cost: 13500,
    value: 27000,
    extra_cost_share: null,
    last_cost: 14000,
    stock_movement_id: null,
    ...over,
  };
}

export function backendGrn(over: Partial<GrnDetail> = {}): GrnDetail {
  return {
    id: 7,
    number: 'GRN-2026-0007',
    status: 'POSTED',
    business_date: '2026-12-16',
    supplier_id: 3,
    supplier_name: 'Lanka Parts',
    supplier_invoice_no: 'INV-88',
    supplier_invoice_date: '2026-12-15',
    supplier_invoice_total: 27000,
    payment_type: 'CREDIT',
    notes: null,
    totals: backendGrnTotals(),
    lines: [backendGrnLine()],
    extra_costs: [],
    posted_at: '2026-12-16T09:00:00Z',
    reversed_at: null,
    printed_count: 0,
    ...over,
  };
}

export function backendGrnSummary(over: Partial<GrnSummary> = {}): GrnSummary {
  return {
    id: 7,
    number: 'GRN-2026-0007',
    status: 'POSTED',
    business_date: '2026-12-16',
    supplier_id: 3,
    supplier_name: 'Lanka Parts',
    supplier_invoice_no: 'INV-88',
    grand_total: 27000,
    line_count: 1,
    ...over,
  };
}

export function backendGrnExtra(over: Partial<GrnExtraCostDetail> = {}): GrnExtraCostDetail {
  return {
    id: 1,
    description: 'Freight',
    amount: 500,
    payable_to: 'SUPPLIER',
    payee_supplier_id: null,
    gl_account_id: null,
    ...over,
  };
}

export function backendWarning(over: Partial<Warning> = {}): Warning {
  return {
    code: 'INVOICE_TOTAL_DIFFERENCE',
    key: 'INVOICE_TOTAL_DIFFERENCE',
    message: 'The GRN total differs from the supplier invoice total by 50.00',
    details: { difference: 5000 },
    ...over,
  };
}

export function backendStockHistoryLine(over: Partial<StockHistoryLine> = {}): StockHistoryLine {
  return {
    movement_id: 900,
    business_date: '2026-12-16',
    kind: 'GRN',
    qty: 2000,
    unit_cost: 13500,
    total_cost: 27000,
    settlement_cost: null,
    running_qty: 2000,
    running_value: 27000,
    source_type: 'GRN',
    source_id: 7,
    source_line_id: 101,
    party_name: 'Lanka Parts',
    reversal_of_id: null,
    created_at: '2026-12-16T09:00:00Z',
    ...over,
  };
}

export function backendStockHistory(over: Partial<StockHistory> = {}): StockHistory {
  return {
    item_id: 5,
    item_code: 'BRK-001',
    item_description: 'Brake pad',
    unit: 'Nos',
    opening_qty: 0,
    opening_value: 0,
    closing_qty: 2000,
    closing_value: 27000,
    lines: [backendStockHistoryLine()],
    ...over,
  };
}

export function backendValuationItem(over: Partial<ValuationItem> = {}): ValuationItem {
  return {
    item_id: 5,
    item_code: 'BRK-001',
    item_description: 'Brake pad',
    unit: 'Nos',
    qty: 2000,
    unit_cost: 13500,
    value: 27000,
    ...over,
  };
}

export function backendValuation(over: Partial<StockValuation> = {}): StockValuation {
  return {
    as_of: '2026-12-16',
    items: [backendValuationItem()],
    total_value: 27000,
    ...over,
  };
}

// ── F06 / F07 / F10 / F11 (slice 3) ────────────────────────────────────────────

export function backendSalesLine(over: Partial<SalesLineDetail> = {}): SalesLineDetail {
  return {
    line_no: 1,
    item_id: 5,
    item_code: 'BRK-001',
    description: 'Brake pad',
    is_stock: true,
    unit: 'PCS',
    qty: 2000,
    unit_price: 50000,
    discount_bp: 0,
    discount_amount: 0,
    net_unit_price: 50000,
    amount: 100000,
    price_reason: null,
    cost_amount: null,
    approval_id: null,
    stock_movement_id: null,
    ...over,
  };
}

export function backendSalesTender(over: Partial<SalesTenderDetail> = {}): SalesTenderDetail {
  return {
    kind: 'CASH',
    amount: 100000,
    reference: null,
    cheque_id: null,
    cheque_no: null,
    cheque_date: null,
    ...over,
  };
}

export function backendSalesInvoice(over: Partial<SalesInvoiceDetail> = {}): SalesInvoiceDetail {
  return {
    id: 42,
    number: null,
    status: 'DRAFT',
    business_date: '2026-12-16',
    customer_id: null,
    customer_code: null,
    customer_name: null,
    customer_address: null,
    customer_phone: null,
    salesperson_user_id: 1,
    salesperson_name: 'Owner',
    mechanic_id: null,
    mechanic_name: null,
    vehicle_no: null,
    notes: null,
    gross: 100000,
    line_discount_total: 0,
    invoice_discount: 0,
    tax_total: 0,
    rounding: 0,
    net_total: 100000,
    paid_total: 0,
    on_account: 0,
    change_given: 0,
    cost_total: null,
    printed_count: 0,
    posted_at: null,
    void_reason: null,
    voided_at: null,
    lines: [backendSalesLine()],
    tenders: [],
    ...over,
  };
}

export function backendSalesTotals(over: Partial<SalesTotals> = {}): SalesTotals {
  return {
    gross: 100000,
    line_discount_total: 0,
    invoice_discount: 0,
    rounding: 0,
    tax_total: 0,
    net_total: 100000,
    on_account: 0,
    change_given: 0,
    paid_total: 0,
    item_count: 1,
    qty_count: 2000,
    cost_estimate: null,
    profit_estimate: null,
    margin_bp: null,
    ...over,
  };
}

export function backendSalesSummary(over: Partial<SalesInvoiceSummary> = {}): SalesInvoiceSummary {
  return {
    id: 42,
    number: 'INV-0042',
    status: 'POSTED',
    business_date: '2026-12-16',
    customer_name: null,
    salesperson_user_id: 1,
    salesperson_name: 'Owner',
    line_count: 1,
    net_total: 100000,
    on_account: 0,
    printed_count: 0,
    posted_at: '2026-12-16T09:00:00Z',
    ...over,
  };
}

export function backendSalesReturnLine(
  over: Partial<SalesReturnLineDetail> = {},
): SalesReturnLineDetail {
  return {
    line_no: 1,
    original_line_id: 301,
    item_id: 5,
    item_code: 'BRK-001',
    description: 'Brake pad',
    is_stock: true,
    sold_qty: 2000,
    returned_before: 0,
    returnable_qty: 2000,
    qty: 1000,
    unit_price: 50000,
    net_unit_price: 50000,
    amount: 50000,
    condition: 'RESTOCK',
    unit_cost: null,
    cost_amount: null,
    stock_movement_id: null,
    write_off_movement_id: null,
    ...over,
  };
}

export function backendSalesReturn(over: Partial<SalesReturnDetail> = {}): SalesReturnDetail {
  return {
    id: 9,
    number: null,
    status: 'DRAFT',
    business_date: '2026-12-16',
    original_invoice_id: 42,
    original_invoice_number: 'INV-0042',
    customer_id: null,
    customer_name: null,
    reason_code: 'DEFECTIVE',
    reason_note: null,
    refund_method: 'CASH',
    net_total: 50000,
    cost_total: null,
    exchange_invoice_id: null,
    exchange_invoice_number: null,
    lines: [backendSalesReturnLine()],
    posted_at: null,
    printed_count: 0,
    ...over,
  };
}

export function backendSalesReturnSummary(
  over: Partial<SalesReturnSummary> = {},
): SalesReturnSummary {
  return {
    id: 9,
    number: 'RET-0009',
    status: 'POSTED',
    business_date: '2026-12-16',
    original_invoice_id: 42,
    original_invoice_number: 'INV-0042',
    customer_name: null,
    refund_method: 'CASH',
    net_total: 50000,
    ...over,
  };
}

export function backendReceiptTender(over: Partial<ReceiptTenderDetail> = {}): ReceiptTenderDetail {
  return {
    kind: 'CASH',
    amount: 50000,
    reference: null,
    cheque_id: null,
    cheque_no: null,
    cheque_date: null,
    cheque_status: null,
    ...over,
  };
}

export function backendReceiptAllocation(
  over: Partial<ReceiptAllocationDetail> = {},
): ReceiptAllocationDetail {
  return {
    debit_entry_id: 71,
    doc_type: 'INVOICE',
    doc_no: 'INV-0042',
    business_date: '2026-12-01',
    due_date: '2026-12-31',
    original_amount: 100000,
    open_before: 100000,
    amount: 50000,
    discount_amount: 0,
    ...over,
  };
}

export function backendReceipt(over: Partial<ReceiptDetail> = {}): ReceiptDetail {
  return {
    id: 3,
    number: 'RCP-0003',
    status: 'POSTED',
    business_date: '2026-12-16',
    customer_id: 11,
    customer_name: 'Nimal Fernando',
    tender_total: 50000,
    allocated_total: 50000,
    advance_amount: 0,
    settlement_discount: 0,
    notes: null,
    tenders: [backendReceiptTender()],
    allocations: [backendReceiptAllocation()],
    posted_at: '2026-12-16T10:00:00Z',
    reversed_at: null,
    reversal_reason: null,
    printed_count: 0,
    ...over,
  };
}

export function backendArItem(over: Partial<ArItem> = {}): ArItem {
  return {
    entry_id: 71,
    doc_type: 'INVOICE',
    doc_id: 42,
    doc_no: 'INV-0042',
    business_date: '2026-12-01',
    due_date: '2026-12-31',
    original_amount: 100000,
    open_amount: 50000,
    status: 'PARTLY_PAID',
    overdue_days: 0,
    ...over,
  };
}

export function backendLedgerLine(over: Partial<ArLedgerLine> = {}): ArLedgerLine {
  return {
    entry_id: 71,
    business_date: '2026-12-01',
    doc_type: 'INVOICE',
    doc_no: 'INV-0042',
    debit: 100000,
    credit: 0,
    running_balance: 100000,
    ...over,
  };
}

export function backendAgeingRow(over: Partial<AgeingRow> = {}): AgeingRow {
  return {
    customer_id: 11,
    customer_code: 'A0011',
    customer_name: 'Nimal Fernando',
    columns: [0, 50000, 0, 0],
    credits: 0,
    total: 50000,
    ...over,
  };
}

export function backendChequeRow(over: Partial<ChequeRow> = {}): ChequeRow {
  return {
    id: 21,
    direction: 'IN',
    status: 'PDC',
    customer_id: 11,
    customer_name: 'Nimal Fernando',
    supplier_id: undefined,
    supplier_name: undefined,
    payee: undefined,
    bank_id: 2,
    bank_name: 'Bank of Ceylon',
    branch: 'Kandy',
    cheque_no: '004512',
    cheque_date: '2026-12-16',
    amount: 75000,
    source_type: 'SALES_INVOICE',
    source_id: 42,
    bank_account_id: undefined,
    deposit_id: undefined,
    cleared_date: undefined,
    return_reason: undefined,
    charges: 0,
    notes: undefined,
    days_until_due: 0,
    row_version: 1,
    ...over,
  };
}

export function backendChequeDetail(over: Partial<ChequeRow> = {}): ChequeDetail {
  return { cheque: backendChequeRow(over), events: [] };
}

export function backendCommissionEntry(over: Partial<CommissionEntry> = {}): CommissionEntry {
  return {
    id: 1,
    mechanic_id: 1,
    invoice_id: 10,
    kind: 'ACCRUAL',
    source_type: 'SALE',
    doc_no: 'INV-000010',
    business_date: '2026-12-10',
    tier_month: null,
    base_amount: 100_000,
    amount: 5_000,
    status: 'PAYABLE',
    payment_id: null,
    paid_at: null,
    ...over,
  };
}

export function backendCommissionStatement(
  over: Partial<CommissionStatement> = {},
): CommissionStatement {
  return {
    mechanic: backendMechanic(),
    from: null,
    to: null,
    lines: [],
    base_total: 0,
    commission_total: 0,
    paid_total: 0,
    balance_due: 0,
    ...over,
  };
}

export function backendCommissionPayment(over: Partial<CommissionPayment> = {}): CommissionPayment {
  return {
    id: 1,
    number: 'CP-000001',
    business_date: '2026-12-15',
    mechanic_id: 1,
    mechanic_name: 'Sunil Mechanic',
    amount: 5_000,
    method: 'CASH',
    cash_account_id: 1,
    bank_account_id: null,
    cheque_id: null,
    cheque_no: null,
    journal_number: 'JE-000001',
    notes: null,
    printed_count: 0,
    reversal: null,
    entries: [],
    ...over,
  };
}

export function backendCommissionSettlement(
  over: Partial<CommissionTierSettlement> = {},
): CommissionTierSettlement {
  return {
    mechanic_id: 1,
    month: '2026-11',
    sales_base: 1_200_000,
    commission: 33_000,
    provisional: 32_000,
    adjustment: 1_000,
    entry: null,
    ...over,
  };
}
