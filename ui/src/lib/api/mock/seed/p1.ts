import type {
  AuditEntry,
  Cheque,
  CommissionEntry,
  Customer,
  Grn,
  Item,
  Mechanic,
  Quotation,
  QuotationLine,
  QuotationStatus,
  SalesInvoice,
  SalesReturn,
  SalesReturnLine,
  Supplier,
  Ymd,
} from '../../types';
import { addDays } from '../../../format/date';
import { divRoundHalfUp, normaliseLine } from '../rules/invoice';

export interface SeededP1 {
  quotations: Quotation[];
  sales_returns: SalesReturn[];
  cheques: Cheque[];
  commission_entries: CommissionEntry[];
  audit_log: AuditEntry[];
}

export interface P1SeedInput {
  today: Ymd;
  items: Item[];
  customers: Customer[];
  suppliers: Supplier[];
  mechanics: Mechanic[];
  invoices: SalesInvoice[];
  grns: Grn[];
}

function isoAt(date: Ymd, hour: number, minute: number): string {
  return new Date(
    `${date}T${String(hour).padStart(2, '0')}:${String(minute).padStart(2, '0')}:00+05:30`,
  ).toISOString();
}

function quotationLine(item: Item, qty: number, discountBp: number, lineNo: number): QuotationLine {
  const base: QuotationLine = {
    line_no: lineNo,
    item_id: item.id,
    item_code: item.code,
    description: item.description,
    qty,
    unit: item.unit,
    unit_price: item.selling_price,
    discount_bp: discountBp,
    discount_amount: 0,
    net_unit_price: item.selling_price,
    amount: 0,
  };
  return normaliseLine(base);
}

/** F08 seed: 8 quotations across QT-000024…QT-000031 with every status represented. */
function buildQuotations(input: P1SeedInput): Quotation[] {
  const { today, items, customers } = input;
  const pool = items.filter((i) => i.is_active);
  const pick = (offset: number): Item | undefined => pool[(offset * 7 + 3) % pool.length];
  const statuses: QuotationStatus[] = [
    'DRAFT',
    'ISSUED',
    'ISSUED',
    'CONVERTED',
    'EXPIRED',
    'CANCELLED',
    'DRAFT',
    'ISSUED',
  ];
  const rows: Quotation[] = [];
  for (let i = 0; i < 8; i++) {
    const business_date = addDays(today, -14 + i * 2);
    const valid_until = i === 4 ? addDays(today, -2) : addDays(business_date, 14);
    const customer = customers[(i * 3 + 1) % customers.length] ?? null;
    const lines: QuotationLine[] = [];
    for (let n = 0; n < 2 + (i % 2); n++) {
      const item = pick(i + n);
      if (!item) continue;
      lines.push(quotationLine(item, n === 0 ? 2000 : 1000, n === 1 ? 500 : 0, lines.length + 1));
    }
    const grossRounded = lines.reduce((a, l) => a + divRoundHalfUp(l.qty * l.unit_price, 1000), 0);
    const discountRounded = lines.reduce(
      (a, l) => a + divRoundHalfUp(l.qty * l.discount_amount, 1000),
      0,
    );
    const status = valid_until < today && statuses[i] === 'ISSUED' ? 'EXPIRED' : statuses[i]!;
    rows.push({
      id: i + 1,
      number: `QT-${String(24 + i).padStart(6, '0')}`,
      kind: i === 5 ? 'PROFORMA' : 'QUOTE',
      revision: 1,
      business_date,
      valid_until,
      status,
      customer_id: customer?.id ?? null,
      customer_name: customer?.name ?? 'Walk-in',
      customer_phone: customer?.mobile ?? '',
      salesperson_user_id: i % 3 === 0 ? 2 : 3,
      salesperson_name: i % 3 === 0 ? 'Nimali Fernando' : 'Kasun Jayasinghe',
      mechanic_id: i % 2 === 0 ? (i % 8) + 1 : null,
      lines,
      gross: grossRounded,
      discount: discountRounded,
      net_total: grossRounded - discountRounded,
      notes: i === 6 ? 'Waiting for the customer to confirm the colour.' : '',
      converted_invoice_id: status === 'CONVERTED' ? 1 : null,
      created_at: isoAt(business_date, 10, i * 5),
    });
  }
  return rows;
}

/** F07 seed: 4 posted returns numbered SR-000009…SR-000012 against seeded invoices. */
function buildReturns(input: P1SeedInput): SalesReturn[] {
  const { today, invoices } = input;
  const posted = invoices.filter((i) => i.status === 'POSTED').slice(0, 4);
  const rows: SalesReturn[] = [];
  posted.forEach((invoice, i) => {
    const source = invoice.lines[0];
    if (!source) return;
    const unitCost = divRoundHalfUp((source.cost_amount ?? 0) * 1000, source.qty || 1);
    const returnQty = Math.min(source.qty, 1000);
    const line: SalesReturnLine = {
      line_no: 1,
      original_line_no: source.line_no,
      original_line_id: null,
      item_id: source.item_id,
      item_code: source.item_code,
      description: source.description,
      unit: source.unit,
      sold_qty: source.qty,
      already_returned: 0,
      return_qty: returnQty,
      unit_price: source.unit_price,
      net_unit_price: source.net_unit_price,
      amount: divRoundHalfUp(returnQty * source.net_unit_price, 1000),
      condition: i === 3 ? 'DAMAGED' : 'RESTOCK',
      unit_cost: unitCost,
    };
    const net = line.amount;
    const business_date = addDays(today, -10 + i * 2);
    rows.push({
      id: i + 1,
      number: `SR-${String(9 + i).padStart(6, '0')}`,
      business_date,
      status: 'POSTED',
      original_invoice_id: invoice.id,
      original_invoice_no: invoice.number,
      customer_id: invoice.customer_id,
      customer_name: invoice.customer_name,
      reason: (['WRONG_PART', 'DEFECTIVE', 'NOT_NEEDED', 'WARRANTY'] as const)[i % 4]!,
      note: i === 1 ? 'Customer brought the wrong part back.' : '',
      refund_method: i % 2 === 0 ? 'CASH' : 'ACCOUNT',
      refund_amount: net,
      net_total: net,
      cost_total: divRoundHalfUp(line.unit_cost * returnQty, 1000),
      posted_at: isoAt(business_date, 11, i * 4),
      posted_by: 'CASH',
      client_request_id: `seed-return-${i + 1}`,
      lines: [line],
    });
  });
  return rows;
}

/** F11 seed: received, PDC, deposited, cleared, returned and issued cheques. */
function buildCheques(input: P1SeedInput): Cheque[] {
  const { today, customers, suppliers, invoices } = input;
  const banks = ['Bank of Ceylon', 'People’s Bank', 'Commercial Bank', 'Sampath Bank'];
  const customer = (i: number): Customer | undefined => customers[(i + 2) % customers.length];
  const supplier = (i: number): Supplier | undefined => suppliers[i % suppliers.length];
  const base: Omit<Cheque, 'id'>[] = [
    {
      direction: 'IN',
      status: 'RECEIVED',
      customer_id: customer(0)?.id ?? null,
      customer_name: customer(0)?.name ?? null,
      supplier_id: null,
      supplier_name: null,
      payee: customer(0)?.name ?? 'Customer',
      bank: banks[0]!,
      branch: 'Kurunegala',
      cheque_no: '401201',
      cheque_date: today,
      received_date: today,
      amount: 185000,
      source_type: 'INVOICE',
      source_no: invoices[0]?.number ?? 'INV-000191',
      deposit_id: null,
      return_reason: null,
      charges: 0,
      notes: '',
    },
    {
      direction: 'IN',
      status: 'PDC',
      customer_id: customer(1)?.id ?? null,
      customer_name: customer(1)?.name ?? null,
      supplier_id: null,
      supplier_name: null,
      payee: customer(1)?.name ?? 'Customer',
      bank: banks[1]!,
      branch: 'Kandy',
      cheque_no: '558842',
      cheque_date: addDays(today, 10),
      received_date: today,
      amount: 420000,
      source_type: 'INVOICE',
      source_no: invoices[1]?.number ?? 'INV-000192',
      deposit_id: null,
      return_reason: null,
      charges: 0,
      notes: 'Post-dated to the customer’s pay day.',
    },
    {
      direction: 'IN',
      status: 'DEPOSITED',
      customer_id: customer(3)?.id ?? null,
      customer_name: customer(3)?.name ?? null,
      supplier_id: null,
      supplier_name: null,
      payee: customer(3)?.name ?? 'Customer',
      bank: banks[2]!,
      branch: 'Colombo 03',
      cheque_no: '770145',
      cheque_date: addDays(today, -2),
      received_date: addDays(today, -3),
      amount: 96000,
      source_type: 'INVOICE',
      source_no: invoices[2]?.number ?? 'INV-000193',
      deposit_id: 1,
      return_reason: null,
      charges: 0,
      notes: '',
    },
    {
      direction: 'IN',
      status: 'CLEARED',
      customer_id: customer(4)?.id ?? null,
      customer_name: customer(4)?.name ?? null,
      supplier_id: null,
      supplier_name: null,
      payee: customer(4)?.name ?? 'Customer',
      bank: banks[3]!,
      branch: 'Kurunegala',
      cheque_no: '662010',
      cheque_date: addDays(today, -6),
      received_date: addDays(today, -7),
      amount: 250000,
      source_type: 'RECEIPT',
      source_no: 'RC-000117',
      deposit_id: 2,
      return_reason: null,
      charges: 0,
      notes: '',
    },
    {
      direction: 'IN',
      status: 'RETURNED',
      customer_id: customer(5)?.id ?? null,
      customer_name: customer(5)?.name ?? null,
      supplier_id: null,
      supplier_name: null,
      payee: customer(5)?.name ?? 'Customer',
      bank: banks[0]!,
      branch: 'Dambulla',
      cheque_no: '401336',
      cheque_date: addDays(today, -4),
      received_date: addDays(today, -5),
      amount: 150000,
      source_type: 'INVOICE',
      source_no: invoices[3]?.number ?? 'INV-000194',
      deposit_id: 3,
      return_reason: 'Insufficient funds',
      charges: 1500,
      notes: 'Customer will settle in cash.',
    },
    {
      direction: 'OUT',
      status: 'ISSUED',
      customer_id: null,
      customer_name: null,
      supplier_id: supplier(1)?.id ?? null,
      supplier_name: supplier(1)?.name ?? null,
      payee: supplier(1)?.name ?? 'Supplier',
      bank: banks[2]!,
      branch: 'Colombo 03',
      cheque_no: '880021',
      cheque_date: addDays(today, 5),
      received_date: today,
      amount: 175000,
      source_type: 'SUPPLIER_PAYMENT',
      source_no: 'SP-000052',
      deposit_id: null,
      return_reason: null,
      charges: 0,
      notes: 'Post-dated supplier payment.',
    },
  ];
  return base.map((c, i) => ({ ...c, id: i + 1 }));
}

/** F15 seed: commission entries derived from the seeded invoices that carry a mechanic. */
function buildCommission(input: P1SeedInput): CommissionEntry[] {
  const { invoices, mechanics } = input;
  const byId = new Map(mechanics.map((m) => [m.id, m]));
  const entries: CommissionEntry[] = [];
  let id = 0;
  for (const invoice of invoices) {
    if (invoice.status !== 'POSTED' || invoice.mechanic_id === null) continue;
    const mechanic = byId.get(invoice.mechanic_id);
    if (!mechanic || mechanic.commission_bp <= 0) continue;
    const base = invoice.totals.net_total;
    const amount = divRoundHalfUp(base * mechanic.commission_bp, 10000);
    id += 1;
    const status =
      id % 5 === 0 ? 'PAID' : id % 3 === 0 ? 'PAYABLE' : ('PENDING' as CommissionEntry['status']);
    entries.push({
      id,
      mechanic_id: mechanic.id,
      business_date: invoice.business_date,
      source_type: 'INVOICE',
      source_no: invoice.number,
      description: `Commission on ${invoice.number}`,
      base_amount: base,
      amount,
      status,
    });
  }
  return entries;
}

const ACTIONS = ['LOGIN', 'POST', 'UPDATE', 'PRINT', 'SETTINGS', 'BACKUP', 'VOID', 'CREATE'];
const ENTITIES = ['invoice', 'customer', 'item', 'grn', 'setting', 'user', 'receipt', 'cheque'];
const USERS = ['CASH', 'MGR', 'OWNER', 'STORE', 'ACC'];

/** F21 seed: deterministic history so the audit screen has something to filter. */
function buildAudit(input: P1SeedInput): AuditEntry[] {
  const { today } = input;
  const rows: AuditEntry[] = [];
  for (let i = 0; i < 112; i++) {
    const day = addDays(today, -13 + Math.floor(i / 9));
    const action = ACTIONS[i % ACTIONS.length]!;
    const entity = ENTITIES[(i * 3) % ENTITIES.length]!;
    const user = USERS[(i * 2) % USERS.length]!;
    rows.push({
      id: i + 1,
      at: isoAt(day, 8 + (i % 10), (i * 7) % 60),
      user_code: user,
      action,
      entity,
      detail:
        action === 'LOGIN'
          ? 'Signed in'
          : action === 'SETTINGS'
            ? `settings.${entity} changed`
            : `${action.toLowerCase()} ${entity} ${1000 + i}`,
    });
  }
  return rows;
}

export function buildP1(input: P1SeedInput): SeededP1 {
  return {
    quotations: buildQuotations(input),
    sales_returns: buildReturns(input),
    cheques: buildCheques(input),
    commission_entries: buildCommission(input),
    audit_log: buildAudit(input),
  };
}
