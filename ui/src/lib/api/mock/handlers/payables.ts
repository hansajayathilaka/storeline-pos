import type {
  ApEntry,
  ApOpenItem,
  CardItem,
  SupplierCard,
  SupplierNote,
  SupplierNoteLine,
  SupplierNotePostRequest,
  SupplierNotePostResult,
} from '../../types';
import { apLedgerFor, openApItemsFor } from '../rules/ap';
import { nextId } from '../rules/ar';
import { writeAudit } from './audit';
import { fail, requirePermission, type HandlerTable } from './context';
import { mockPartyTax } from './master';
import { nextSeriesNumber } from './receivables';

const SUPPLIER_PERMS = ['suppliers.edit', 'stock.receive', 'payables.payment'];

export const payablesHandlers: HandlerTable = {
  suppliers_get(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    const supplier = ctx.db.suppliers.find((s) => s.id === req.id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    return structuredClone(supplier);
  },

  suppliers_tax_status_set(ctx, req) {
    requirePermission(ctx, 'suppliers.edit');
    const supplier = ctx.db.suppliers.find((s) => s.id === req.id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    const tax = mockPartyTax(req.tax_status, req.tax_no ?? '');
    supplier.tax_status = tax.tax_status;
    supplier.tax_no = tax.tax_no;
    return structuredClone(supplier);
  },

  suppliers_card(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    const supplier = ctx.db.suppliers.find((s) => s.id === req.id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    const today = ctx.db.anchor_date;
    const open_items = openApItemsFor(ctx.db, supplier.id, today, false);
    const ledger = apLedgerFor(ctx.db, supplier.id);
    const open_total = open_items.reduce((a, i) => a + i.open_amount, 0);
    const overdue_total = open_items
      .filter((i) => i.open_amount > 0 && i.due_date < today)
      .reduce((a, i) => a + i.open_amount, 0);
    const grns = ctx.db.grns
      .filter((g) => g.supplier_id === supplier.id && g.status === 'POSTED')
      .slice()
      .sort((a, b) => b.business_date.localeCompare(a.business_date) || b.id - a.id);
    const lastGrn = grns[0];
    // Items supplied: one row per item, the latest GRN first; `times` counts GRNs.
    const supplied = new Map<number, CardItem>();
    for (const g of grns) {
      const seen = new Set<number>();
      for (const l of g.lines) {
        let row = supplied.get(l.item_id);
        if (!row) {
          row = {
            item_id: l.item_id,
            code: l.item_code,
            description: l.description,
            qty: 0,
            last_unit_price: l.unit_cost,
            last_date: g.business_date,
            times: 0,
          };
          supplied.set(l.item_id, row);
        }
        row.qty += l.qty;
        if (!seen.has(l.item_id)) {
          seen.add(l.item_id);
          row.times += 1;
        }
      }
    }
    const card: SupplierCard = {
      supplier: structuredClone(supplier),
      open_total,
      overdue_total,
      open_items,
      ledger,
      last_grn: lastGrn
        ? {
            id: lastGrn.id,
            number: lastGrn.number,
            business_date: lastGrn.business_date,
            grand_total: lastGrn.totals.grand_total,
          }
        : null,
      last_payment: null,
      items_supplied: [...supplied.values()]
        .sort((a, b) => b.last_date.localeCompare(a.last_date) || a.code.localeCompare(b.code))
        .slice(0, 20),
    };
    return structuredClone(card);
  },

  // F12-FR-030/031: a supplier credit note (SCN-) reduces what is owed, a debit note (SDN-) raises it.
  supplier_note_post(ctx, req: SupplierNotePostRequest): SupplierNotePostResult {
    const user = requirePermission(ctx, 'payables.adjust');
    const supplier = ctx.db.suppliers.find((x) => x.id === req.supplier_id);
    if (!supplier) fail('NOT_FOUND', 'That supplier no longer exists.');
    const reason = req.reason.trim();
    if (reason === '' || reason.length > 200)
      fail('VALIDATION', 'Enter a reason of up to 200 characters.');
    if (req.lines.length === 0) fail('VALIDATION', 'Add at least one line.');
    const businessDate = req.business_date ?? ctx.db.anchor_date;
    if (businessDate > ctx.db.anchor_date)
      fail('VALIDATION', 'A note cannot be dated in the future.');
    const isCredit = req.kind === 'CREDIT';
    const number = nextSeriesNumber(ctx, isCredit ? 'SCN' : 'SDN');
    const lines: SupplierNoteLine[] = [];
    const settled: { item: ApOpenItem; amount: number }[] = [];
    let total = 0;

    req.lines.forEach((l, i) => {
      if (l.description.trim() === '') fail('VALIDATION', 'Each line needs a description.');
      let item: ApOpenItem | undefined;
      if (l.owed_entry_id !== undefined) {
        if (!isCredit) fail('VALIDATION', 'A debit note does not settle an invoice.');
        item = ctx.db.ap_open_items.find(
          (x) => x.id === l.owed_entry_id && x.supplier_id === supplier.id,
        );
        if (!item || item.open_amount <= 0)
          fail('VALIDATION', 'That supplier invoice has no open amount.');
      }
      let amount: number;
      if (l.percent_bp !== undefined) {
        if (!item) fail('VALIDATION', 'A percentage needs the invoice it applies to.');
        amount = Math.round((item.open_amount * l.percent_bp) / 10000);
      } else {
        amount = l.amount ?? 0;
      }
      if (!(amount > 0)) fail('VALIDATION', 'Each line needs an amount above zero.');
      if (item && amount > item.open_amount)
        fail('VALIDATION', `The note is more than the open amount of ${item.doc_no}.`);
      if (item) settled.push({ item, amount });
      total += amount;
      lines.push({
        line_no: i + 1,
        owed_entry_id: item?.id ?? null,
        invoice_no: item ? item.supplier_invoice_no || item.doc_no : null,
        description: l.description,
        // Lines without an invoice go to Discount received (the demo has no GL, so no account).
        gl_account_id: 0,
        gl_account_code: item ? '' : 'DISCOUNT.RECEIVED',
        amount,
      });
    });

    const entryId = nextId(ctx.db.ap_entries);
    for (const { item, amount } of settled) item.open_amount -= amount;
    // The part not settled against an invoice stays on account: a debit, or a credit note's excess.
    const unsettled = lines
      .filter((l) => l.owed_entry_id === null)
      .reduce((a, l) => a + l.amount, 0);
    if (unsettled > 0) {
      ctx.db.ap_open_items.push({
        id: nextId(ctx.db.ap_open_items),
        supplier_id: supplier.id,
        doc_type: isCredit ? 'SUPPLIER_CREDIT_NOTE' : 'SUPPLIER_DEBIT_NOTE',
        doc_id: null,
        doc_no: number,
        supplier_invoice_no: '',
        doc_date: businessDate,
        due_date: businessDate,
        original_amount: isCredit ? -unsettled : unsettled,
        open_amount: isCredit ? -unsettled : unsettled,
        status: 'OPEN',
        overdue_days: 0,
      });
    }
    ctx.db.ap_entries.push({
      id: entryId,
      supplier_id: supplier.id,
      business_date: businessDate,
      doc_type: isCredit ? 'SUPPLIER_CREDIT_NOTE' : 'SUPPLIER_DEBIT_NOTE',
      doc_id: null,
      doc_no: number,
      description: reason,
      debit: isCredit ? total : 0,
      credit: isCredit ? 0 : total,
      running_balance: 0,
    });

    const note: SupplierNote = {
      id: entryId,
      number,
      kind: req.kind,
      business_date: businessDate,
      supplier_id: supplier.id,
      supplier_name: supplier.name,
      reason,
      total,
      lines,
      journal_number: null,
    };
    writeAudit(ctx, 'POST', 'supplier_note', `${number} for ${supplier.name} (${user.code})`);
    return structuredClone<SupplierNotePostResult>({ note });
  },

  ap_ledger(ctx, req) {
    requirePermission(ctx, ...SUPPLIER_PERMS);
    if (!ctx.db.suppliers.some((s) => s.id === req.supplier_id))
      fail('NOT_FOUND', 'That supplier no longer exists.');
    const rows: ApEntry[] = apLedgerFor(ctx.db, req.supplier_id, req.from, req.to);
    return structuredClone(rows);
  },
};
