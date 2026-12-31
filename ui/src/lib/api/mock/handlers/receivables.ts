import type {
  ArEntry,
  ArWriteOffRequest,
  ArWriteOffResult,
  ArWriteOffRow,
  CardCheque,
  CardItem,
  Customer,
  CustomerCard,
  CustomerNote,
  CustomerNoteLineInput,
  CustomerNoteKind,
  CustomerNotePostRequest,
  CustomerNotePostResult,
  GlAccount,
  GlAccountsListResponse,
  Receipt,
  ReceiptPostResult,
  ReceiptValidateResult,
  Ymd,
} from '../../types';
import {
  computeAgeing,
  ledgerFor,
  nextId,
  openItemsFor,
  proposedAllocations,
  syncCustomer,
} from '../rules/ar';
import { writeAudit } from './audit';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

function receiptNumber(ctx: Ctx): string {
  const series = ctx.db.number_series.find((s) => s.doc_type === 'RECEIPT');
  if (!series) fail('CONFLICT', 'The receipt number series is missing.');
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date(ctx.now()).toISOString();
  return number;
}

/** The next number of a document series (`CN`, `DN`, `SCN`, `SDN`, `RECEIPT`, …). */
export function nextSeriesNumber(ctx: Ctx, docType: string): string {
  const series = ctx.db.number_series.find((s) => s.doc_type === docType);
  if (!series) fail('CONFLICT', `The ${docType} number series is missing.`);
  const number = `${series.prefix}${String(series.next_number).padStart(series.padding, '0')}`;
  series.last_used = series.next_number;
  series.next_number += 1;
  series.updated_at = new Date(ctx.now()).toISOString();
  return number;
}

interface CustomerNoteInput {
  kind: CustomerNoteKind;
  customer: Customer;
  reason: string;
  lines: CustomerNoteLineInput[];
  businessDate: Ymd;
  source: 'MANUAL' | 'WRITE_OFF';
}

/**
 * Posts a customer note (F10-FR-030/031) in the demo ledger: a credit note settles the customer's
 * open debits oldest first (a line naming an invoice settles that invoice), and any excess stays on
 * account as an advance; a debit note opens a new receivable. The demo has no GL, so the lines carry
 * no account.
 */
function postCustomerNote(ctx: Ctx, input: CustomerNoteInput): CustomerNote {
  const { customer, kind, businessDate } = input;
  const isCredit = kind === 'CREDIT';
  const total = input.lines.reduce((a, l) => a + l.amount, 0);
  const number = nextSeriesNumber(ctx, isCredit ? 'CN' : 'DN');
  const entryId = nextId(ctx.db.ar_entries);
  let advanceAmount = 0;

  if (isCredit) {
    // Lines that name an invoice settle that invoice first; the rest settles oldest first.
    let explicit = 0;
    for (const line of input.lines) {
      if (line.debit_entry_id === undefined) continue;
      const item = ctx.db.ar_open_items.find((i) => i.id === line.debit_entry_id);
      if (!item || item.customer_id !== customer.id || item.open_amount <= 0) {
        fail('VALIDATION', 'That invoice has no open amount to settle.');
      }
      if (line.amount > item.open_amount) {
        fail('VALIDATION', `The note is more than the open amount of ${item.doc_no}.`);
      }
      item.open_amount -= line.amount;
      explicit += line.amount;
    }
    // A write-off settles the oldest open items; a manual note without an invoice stays on account.
    const rest = total - explicit;
    if (input.source === 'WRITE_OFF') {
      const proposed = proposedAllocations(ctx.db, customer.id, rest);
      for (const a of proposed.allocations) {
        const item = ctx.db.ar_open_items.find((i) => i.id === a.open_item_id);
        if (item) item.open_amount -= a.proposed;
      }
      advanceAmount = proposed.advance_amount;
    } else {
      advanceAmount = rest;
    }
    if (advanceAmount > 0) {
      ctx.db.ar_open_items.push({
        id: nextId(ctx.db.ar_open_items),
        customer_id: customer.id,
        doc_type: 'ADVANCE',
        doc_id: null,
        doc_no: number,
        doc_date: businessDate,
        due_date: businessDate,
        original_amount: -advanceAmount,
        open_amount: -advanceAmount,
        status: 'OPEN',
        overdue_days: 0,
      });
    }
  } else {
    ctx.db.ar_open_items.push({
      id: nextId(ctx.db.ar_open_items),
      customer_id: customer.id,
      doc_type: 'DEBIT_NOTE',
      doc_id: null,
      doc_no: number,
      doc_date: businessDate,
      due_date: businessDate,
      original_amount: total,
      open_amount: total,
      status: 'OPEN',
      overdue_days: 0,
    });
  }

  ctx.db.ar_entries.push({
    id: entryId,
    customer_id: customer.id,
    business_date: businessDate,
    doc_type: isCredit ? 'CUSTOMER_CREDIT_NOTE' : 'CUSTOMER_DEBIT_NOTE',
    doc_id: null,
    doc_no: number,
    description: input.reason,
    debit: isCredit ? 0 : total,
    credit: isCredit ? total : 0,
    running_balance: 0,
  });
  syncCustomer(ctx.db, customer.id, ctx.db.anchor_date);

  return {
    id: entryId,
    number,
    kind,
    source: input.source,
    business_date: businessDate,
    customer_id: customer.id,
    customer_name: customer.name,
    reason: input.reason,
    total,
    allocated_total: isCredit ? total - advanceAmount : 0,
    lines: input.lines.map((l, i) => ({
      line_no: i + 1,
      debit_entry_id: l.debit_entry_id ?? null,
      doc_no: null,
      description: l.description,
      gl_account_id: l.gl_account_id ?? 0,
      gl_account_code: '',
      amount: l.amount,
    })),
    journal_number: null,
  };
}

/** Open balance of a customer: Σ open items, an advance counted negative. */
function customerBalance(ctx: Ctx, customerId: number): number {
  return ctx.db.ar_open_items
    .filter((i) => i.customer_id === customerId)
    .reduce((a, i) => a + i.open_amount, 0);
}

/** A small demo chart of accounts for the note line pickers (the demo has no full chart). */
const DEMO_GL_ACCOUNTS: GlAccount[] = [
  {
    id: 1200,
    code: '1200',
    name: 'Accounts receivable',
    type: 'ASSET',
    sub_type: 'AR',
    parent_id: null,
    is_control: true,
    control_kind: 'AR',
    is_cash: false,
    is_bank: false,
    allow_manual: false,
    is_active: true,
    has_postings: true,
    row_version: 1,
  },
  {
    id: 1020,
    code: '1020',
    name: 'Cash in hand',
    type: 'ASSET',
    sub_type: '',
    parent_id: null,
    is_control: false,
    control_kind: null,
    is_cash: true,
    is_bank: false,
    allow_manual: true,
    is_active: true,
    has_postings: false,
    row_version: 1,
  },
  {
    id: 4100,
    code: '4100',
    name: 'Other income',
    type: 'INCOME',
    sub_type: '',
    parent_id: null,
    is_control: false,
    control_kind: null,
    is_cash: false,
    is_bank: false,
    allow_manual: true,
    is_active: true,
    has_postings: false,
    row_version: 1,
  },
  {
    id: 5200,
    code: '5200',
    name: 'Discount allowed',
    type: 'EXPENSE',
    sub_type: '',
    parent_id: null,
    is_control: false,
    control_kind: null,
    is_cash: false,
    is_bank: false,
    allow_manual: true,
    is_active: true,
    has_postings: false,
    row_version: 1,
  },
  {
    id: 5300,
    code: '5300',
    name: 'Bad debts',
    type: 'EXPENSE',
    sub_type: '',
    parent_id: null,
    is_control: false,
    control_kind: null,
    is_cash: false,
    is_bank: false,
    allow_manual: true,
    is_active: true,
    has_postings: false,
    row_version: 1,
  },
];

export const receivablesHandlers: HandlerTable = {
  customers_card(ctx, req) {
    requireSession(ctx);
    const customer = ctx.db.customers.find((c) => c.id === req.id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    const today = ctx.db.anchor_date;
    const open_items = openItemsFor(ctx.db, customer.id, today, false);
    const ledger = ledgerFor(ctx.db, customer.id);
    const open_total = open_items.reduce((a, i) => a + i.open_amount, 0);
    const overdue_total = open_items
      .filter((i) => i.open_amount > 0 && i.due_date < today)
      .reduce((a, i) => a + i.open_amount, 0);
    const invoices = ctx.db.sales_invoices
      .filter((i) => i.customer_id === customer.id)
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastInvoice = invoices[0];
    const receipts = ctx.db.receipts
      .filter((r) => r.customer_id === customer.id)
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastReceipt = receipts[0];
    const cheques_held: CardCheque[] = ctx.db.cheques
      .filter(
        (c) =>
          c.direction === 'IN' &&
          c.customer_id === customer.id &&
          (c.status === 'RECEIVED' || c.status === 'PDC'),
      )
      .sort((a, b) => a.cheque_date.localeCompare(b.cheque_date) || a.id - b.id)
      .map((c) => ({
        id: c.id,
        cheque_no: c.cheque_no,
        bank_name: c.bank,
        cheque_date: c.cheque_date,
        amount: c.amount,
        status: c.status,
      }));
    // Items bought: one row per item, the latest invoice first; `times` counts invoices.
    const bought = new Map<number, CardItem>();
    for (const inv of invoices.filter((i) => i.status === 'POSTED')) {
      const seen = new Set<number>();
      for (const l of inv.lines) {
        let row = bought.get(l.item_id);
        if (!row) {
          row = {
            item_id: l.item_id,
            code: l.item_code,
            description: l.description,
            qty: 0,
            last_unit_price: l.unit_price,
            last_date: inv.business_date,
            times: 0,
          };
          bought.set(l.item_id, row);
        }
        row.qty += l.qty;
        if (!seen.has(l.item_id)) {
          seen.add(l.item_id);
          row.times += 1;
        }
      }
    }
    const card: CustomerCard = {
      customer: structuredClone(customer),
      credit_available:
        customer.credit_limit > 0 ? Math.max(0, customer.credit_limit - customer.balance) : 0,
      open_total,
      overdue_total,
      as_of: today,
      open_items,
      cheques_held,
      cheques_held_total: cheques_held.reduce((a, c) => a + c.amount, 0),
      items_bought: [...bought.values()].slice(0, 20),
      ledger,
      last_invoice: lastInvoice
        ? {
            id: lastInvoice.id,
            number: lastInvoice.number,
            business_date: lastInvoice.business_date,
            net_total: lastInvoice.totals.net_total,
          }
        : null,
      last_receipt: lastReceipt
        ? {
            id: lastReceipt.id,
            number: lastReceipt.number,
            business_date: lastReceipt.business_date,
            total: lastReceipt.total,
          }
        : null,
    };
    return structuredClone(card);
  },

  // The chart of accounts for the note line pickers (F10-FR-030, F12-FR-031).
  gl_accounts_list(ctx): GlAccountsListResponse {
    requireSession(ctx);
    return structuredClone<GlAccountsListResponse>({ accounts: DEMO_GL_ACCOUNTS });
  },

  // F10-FR-030: a customer credit note (CN-) or debit note (DN-).
  customer_note_post(ctx, req: CustomerNotePostRequest): CustomerNotePostResult {
    const user = requirePermission(ctx, 'receivables.adjust');
    const customer = ctx.db.customers.find((c) => c.id === req.customer_id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    const reason = req.reason.trim();
    if (reason === '' || reason.length > 200)
      fail('VALIDATION', 'Enter a reason of up to 200 characters.');
    if (req.lines.length === 0) fail('VALIDATION', 'Add at least one line.');
    for (const l of req.lines) {
      if (l.description.trim() === '') fail('VALIDATION', 'Each line needs a description.');
      if (!(l.amount > 0)) fail('VALIDATION', 'Each line needs an amount above zero.');
    }
    const businessDate = req.business_date ?? ctx.db.anchor_date;
    if (businessDate > ctx.db.anchor_date)
      fail('VALIDATION', 'A note cannot be dated in the future.');
    const note = postCustomerNote(ctx, {
      kind: req.kind,
      customer,
      reason,
      lines: req.lines,
      businessDate,
      source: 'MANUAL',
    });
    writeAudit(ctx, 'POST', 'customer_note', `${note.number} for ${customer.name} (${user.code})`);
    return structuredClone<CustomerNotePostResult>({ note });
  },

  // F10-FR-031: write off the small balances (0 < balance ≤ threshold) to Bad debts.
  ar_write_off(ctx, req: ArWriteOffRequest): ArWriteOffResult {
    requirePermission(ctx, 'receivables.write_off');
    if (req.threshold < 0) fail('VALIDATION', 'The threshold cannot be negative.');
    const reason = req.reason.trim();
    if (reason.length < 3 || reason.length > 200)
      fail('VALIDATION', 'Enter a reason of 3 to 200 characters.');
    const businessDate = req.business_date ?? ctx.db.anchor_date;
    if (businessDate > ctx.db.anchor_date)
      fail('VALIDATION', 'A write-off cannot be dated in the future.');
    const only = req.customer_ids.length > 0 ? new Set(req.customer_ids) : null;
    const eligible: { customer: Customer; balance: number }[] = [];
    for (const c of ctx.db.customers) {
      if (only && !only.has(c.id)) continue;
      const balance = customerBalance(ctx, c.id);
      if (balance > 0 && balance <= req.threshold) eligible.push({ customer: c, balance });
    }
    eligible.sort((a, b) => a.customer.code.localeCompare(b.customer.code));
    const rows: ArWriteOffRow[] = [];
    for (const { customer, balance } of eligible) {
      let note_number: string | null = null;
      if (!req.dry_run) {
        const note = postCustomerNote(ctx, {
          kind: 'CREDIT',
          customer,
          reason,
          lines: [{ description: `Bad debt: ${reason}`, amount: balance }],
          businessDate,
          source: 'WRITE_OFF',
        });
        note_number = note.number;
        writeAudit(ctx, 'POST', 'ar_write_off', `${note.number} for ${customer.name}`);
      }
      rows.push({
        customer_id: customer.id,
        customer_code: customer.code,
        customer_name: customer.name,
        balance,
        amount: balance,
        note_number,
      });
    }
    return structuredClone<ArWriteOffResult>({
      business_date: businessDate,
      threshold: req.threshold,
      posted: !req.dry_run,
      rows,
      total: rows.reduce((a, r) => a + r.amount, 0),
    });
  },

  ar_open_items(ctx, req) {
    requireSession(ctx);
    if (!ctx.db.customers.some((c) => c.id === req.customer_id)) {
      fail('NOT_FOUND', 'That customer no longer exists.');
    }
    return structuredClone(
      openItemsFor(ctx.db, req.customer_id, ctx.db.anchor_date, req.include_settled ?? false),
    );
  },

  ar_ledger(ctx, req) {
    requireSession(ctx);
    if (!ctx.db.customers.some((c) => c.id === req.customer_id)) {
      fail('NOT_FOUND', 'That customer no longer exists.');
    }
    const rows: ArEntry[] = ledgerFor(ctx.db, req.customer_id, req.from, req.to);
    return structuredClone(rows);
  },

  ar_ageing(ctx, req) {
    requirePermission(ctx, 'reports.sales', 'receivables.receipt');
    const bucketsSetting = ctx.db.settings.find((s) => s.key === 'ageing.buckets');
    const boundaries = Array.isArray(bucketsSetting?.value)
      ? (bucketsSetting?.value as number[])
      : [30, 60, 90, 120];
    return structuredClone(computeAgeing(ctx.db, req.as_of ?? ctx.db.anchor_date, boundaries));
  },

  receipt_validate(ctx, req) {
    requirePermission(ctx, 'receivables.receipt');
    const customer = ctx.db.customers.find((c) => c.id === req.customer_id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    if (req.amount < 0) fail('VALIDATION', 'The receipt amount cannot be negative.');
    const open_total = ctx.db.ar_open_items
      .filter((i) => i.customer_id === customer.id && i.open_amount > 0)
      .reduce((a, i) => a + i.open_amount, 0);
    const { allocations, advance_amount } = proposedAllocations(ctx.db, customer.id, req.amount);
    const result: ReceiptValidateResult = {
      customer_id: customer.id,
      customer_name: customer.name,
      open_total,
      warnings: [],
      errors: [],
      allocations,
      advance_amount,
    };
    return structuredClone(result);
  },

  receipt_post(ctx, req) {
    const user = requirePermission(ctx, 'receivables.receipt');
    const clientRequestId = req.client_request_id.trim();
    if (clientRequestId === '') fail('VALIDATION', 'Missing client request id.');

    const existing = ctx.db.receipts.find((r) => r.client_request_id === clientRequestId);
    const customer = ctx.db.customers.find((c) => c.id === req.customer_id);
    if (!customer) fail('NOT_FOUND', 'That customer no longer exists.');
    if (existing) {
      return structuredClone<ReceiptPostResult>({
        receipt: existing,
        customer,
      });
    }

    const tenders = req.tenders.filter((t) => t.amount > 0);
    const total = tenders.reduce((a, t) => a + t.amount, 0);
    if (total <= 0) fail('VALIDATION', 'Enter a receipt amount.');

    const businessDate = req.business_date ?? ctx.db.anchor_date;
    if (businessDate > ctx.db.anchor_date)
      fail('VALIDATION', 'A receipt cannot be dated in the future.');
    const today = ctx.db.anchor_date;
    const { allocations, advance_amount } = proposedAllocations(ctx.db, customer.id, total);

    for (const allocation of allocations) {
      const item = ctx.db.ar_open_items.find((i) => i.id === allocation.open_item_id);
      if (item) item.open_amount -= allocation.proposed;
    }

    const number = receiptNumber(ctx);
    const id = nextId(ctx.db.receipts);
    const receipt: Receipt = {
      id,
      number,
      business_date: businessDate,
      customer_id: customer.id,
      customer_name: customer.name,
      user_id: user.id,
      tenders,
      total,
      applied_amount: total - advance_amount,
      advance_amount,
      note: (req.note ?? '').trim(),
      posted_at: new Date(ctx.now()).toISOString(),
      client_request_id: clientRequestId,
    };
    ctx.db.receipts.push(receipt);

    ctx.db.ar_entries.push({
      id: nextId(ctx.db.ar_entries),
      customer_id: customer.id,
      business_date: businessDate,
      doc_type: 'RECEIPT',
      doc_id: receipt.id,
      doc_no: receipt.number,
      description: `Receipt ${receipt.number}`,
      debit: 0,
      credit: total,
      running_balance: 0,
    });

    if (advance_amount > 0) {
      ctx.db.ar_open_items.push({
        id: nextId(ctx.db.ar_open_items),
        customer_id: customer.id,
        doc_type: 'ADVANCE',
        doc_id: receipt.id,
        doc_no: receipt.number,
        doc_date: businessDate,
        due_date: businessDate,
        original_amount: -advance_amount,
        open_amount: -advance_amount,
        status: 'OPEN',
        overdue_days: 0,
      });
    }

    syncCustomer(ctx.db, customer.id, today);
    writeAudit(ctx, 'POST', 'receipt', `${receipt.number} for ${customer.name}`);
    const updated = ctx.db.customers.find((c) => c.id === customer.id);
    return structuredClone<ReceiptPostResult>({
      receipt,
      customer: updated ?? customer,
    });
  },
};
