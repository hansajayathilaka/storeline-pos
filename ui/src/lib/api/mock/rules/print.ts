import type { CompanyProfile, Grn, PrintKind, PrintPreviewResult, SalesInvoice } from '../../types';
import { formatDate } from '../../../format/date';
import { formatAmount, formatMoney } from '../../../format/money';
import { formatQty } from '../../../format/qty';

export interface RenderedPreview {
  kind: PrintKind;
  columns: number;
  title: string;
  copy_label: string | null;
  lines: string[];
  prototype: boolean;
}

function centre(text: string, width: number): string {
  if (text.length >= width) return text.slice(0, width);
  const left = Math.floor((width - text.length) / 2);
  return `${' '.repeat(left)}${text}`;
}

function wrap(text: string, width: number): string[] {
  const words = text.split(/\s+/).filter(Boolean);
  const out: string[] = [];
  let line = '';
  for (const w of words) {
    if (line === '') line = w;
    else if (`${line} ${w}`.length <= width) line = `${line} ${w}`;
    else {
      out.push(line);
      line = w;
    }
  }
  if (line !== '') out.push(line);
  return out.length > 0 ? out : [''];
}

function pad(text: string, width: number, right = false): string {
  const t = text.length > width ? text.slice(0, width) : text;
  return right ? t.padStart(width) : t.padEnd(width);
}

/** F19-FR-004 / F19-FR-005: fixed-width dot-matrix (100 col) and thermal (42 col) previews. */
export function renderInvoicePreview(
  invoice: SalesInvoice,
  company: CompanyProfile,
  kind: PrintKind,
  copyLabel: string | null,
): RenderedPreview {
  const width = kind === 'DOT_MATRIX' ? 100 : 42;
  const lines: string[] = [];
  const push = (s = ''): void => {
    lines.push(s.slice(0, width).padEnd(width));
  };

  push(centre(company.business_name.toUpperCase(), width));
  for (const a of [company.address1, company.address2, company.address3])
    if (a) push(centre(a, width));
  if (company.phone1) push(centre(`Tel ${company.phone1}`, width));
  if (company.tagline) push(centre(company.tagline, width));
  push();
  push(centre('INVOICE', width));
  if (copyLabel) push(centre(copyLabel, width));
  push();

  push(`Invoice : ${invoice.number}`);
  push(`Date    : ${formatDate(invoice.business_date)}`);
  push(`Cashier : ${invoice.posted_by}`);
  push(`Customer: ${invoice.customer_name || 'Walk-in'}`);
  if (invoice.customer_phone) push(`Phone   : ${invoice.customer_phone}`);
  if (invoice.vehicle_no) push(`Vehicle : ${invoice.vehicle_no}`);
  if (invoice.mechanic_id !== null) push(`Mechanic: #${invoice.mechanic_id}`);
  push();

  const codeW = kind === 'DOT_MATRIX' ? 18 : 0;
  const qtyW = 7;
  const priceW = kind === 'DOT_MATRIX' ? 12 : 10;
  const amountW = kind === 'DOT_MATRIX' ? 14 : 11;
  if (kind === 'DOT_MATRIX') {
    push(
      `${pad('CODE', codeW)} ${pad('DESCRIPTION', width - codeW - qtyW - priceW - amountW - 4)} ${pad('QTY', qtyW, true)} ${pad('PRICE', priceW, true)} ${pad('AMOUNT', amountW, true)}`,
    );
    push('-'.repeat(width));
  } else {
    push('-'.repeat(width));
  }

  for (const l of invoice.lines) {
    const desc = `${l.item_code} ${l.description}`.trim();
    const descLines = kind === 'DOT_MATRIX' ? [desc] : wrap(desc, width);
    const first = descLines[0] ?? '';
    if (kind === 'DOT_MATRIX') {
      push(
        `${pad(first, width - qtyW - priceW - amountW - 4)} ${pad(formatQty(l.qty), qtyW, true)} ${pad(formatAmount(l.net_unit_price), priceW, true)} ${pad(formatAmount(l.amount), amountW, true)}`,
      );
    } else {
      push(first);
      push(
        `${''.padEnd(2)}${pad(`${formatQty(l.qty)} x ${formatAmount(l.net_unit_price)}`, width - 2 - amountW)}${pad(formatAmount(l.amount), amountW, true)}`,
      );
    }
    for (const extra of descLines.slice(1)) push(`  ${extra}`);
    if (l.discount_amount > 0) push(`  Discount ${formatAmount(l.discount_amount)}`);
  }

  push('-'.repeat(width));
  if (kind === 'DOT_MATRIX') {
    push(
      `${pad('', width - amountW - 10)}${pad('Gross', 10, true)}${pad(formatAmount(invoice.totals.gross), amountW, true)}`,
    );
    push(
      `${pad('', width - amountW - 10)}${pad('Discounts', 10, true)}${pad(formatAmount(invoice.totals.line_discount_total + invoice.totals.invoice_discount), amountW, true)}`,
    );
    push(
      `${pad('', width - amountW - 10)}${pad('NET TOTAL', 10, true)}${pad(formatAmount(invoice.totals.net_total), amountW, true)}`,
    );
  } else {
    push(
      `${pad('Gross', width - amountW)}${pad(formatAmount(invoice.totals.gross), amountW, true)}`,
    );
    push(
      `${pad('Discounts', width - amountW)}${pad(formatAmount(invoice.totals.line_discount_total + invoice.totals.invoice_discount), amountW, true)}`,
    );
    push(
      `${pad('NET TOTAL', width - amountW)}${pad(formatAmount(invoice.totals.net_total), amountW, true)}`,
    );
  }
  push();
  push(`Tendered: ${formatMoney(invoice.totals.paid_total + invoice.totals.on_account)}`);
  if (invoice.totals.on_account > 0) push(`On account: ${formatMoney(invoice.totals.on_account)}`);
  push(`Change  : ${formatMoney(invoice.totals.change_given)}`);
  if (invoice.notes) {
    push();
    for (const l of wrap(invoice.notes, width)) push(l);
  }
  push();
  for (const l of wrap(company.document_footer, width)) push(l);
  push();
  push(centre('PROTOTYPE - NOT A REAL INVOICE', width));

  return {
    kind,
    columns: width,
    title: 'INVOICE',
    copy_label: copyLabel,
    lines,
    prototype: true,
  };
}

/** F13-FR-010 / F19: a fixed-width goods-received note for the GRN list and preview. */
export function renderGrnPreview(
  grn: Grn,
  company: CompanyProfile,
  kind: PrintKind,
): PrintPreviewResult {
  const width = kind === 'DOT_MATRIX' ? 100 : 42;
  const lines: string[] = [];
  const push = (s = ''): void => {
    lines.push(s.slice(0, width).padEnd(width));
  };

  push(centre(company.business_name.toUpperCase(), width));
  for (const a of [company.address1, company.address2, company.address3])
    if (a) push(centre(a, width));
  if (company.phone1) push(centre(`Tel ${company.phone1}`, width));
  push();
  push(centre('GOODS RECEIVED NOTE', width));
  push();
  push(`GRN     : ${grn.number}`);
  push(`Date    : ${formatDate(grn.business_date)}`);
  push(`Supplier: ${grn.supplier_name}`);
  push(`Inv no. : ${grn.supplier_invoice_no}`);
  push(`Payment : ${grn.payment_type}`);
  push();

  const codeW = kind === 'DOT_MATRIX' ? 18 : 0;
  const qtyW = 7;
  const costW = kind === 'DOT_MATRIX' ? 12 : 10;
  const valueW = kind === 'DOT_MATRIX' ? 14 : 11;
  if (kind === 'DOT_MATRIX') {
    push(
      `${pad('CODE', codeW)} ${pad('DESCRIPTION', width - codeW - qtyW - costW - valueW - 4)} ${pad('QTY', qtyW, true)} ${pad('COST', costW, true)} ${pad('VALUE', valueW, true)}`,
    );
  }
  push('-'.repeat(width));
  for (const l of grn.lines) {
    const desc = `${l.item_code} ${l.description}`.trim();
    if (kind === 'DOT_MATRIX') {
      push(
        `${pad(desc, width - qtyW - costW - valueW - 4)} ${pad(formatQty(l.qty), qtyW, true)} ${pad(formatAmount(l.landed_unit_cost), costW, true)} ${pad(formatAmount(l.value), valueW, true)}`,
      );
    } else {
      push(wrap(desc, width)[0] ?? '');
      push(
        `${''.padEnd(2)}${pad(`${formatQty(l.qty)} x ${formatAmount(l.landed_unit_cost)}`, width - 2 - valueW)}${pad(formatAmount(l.value), valueW, true)}`,
      );
    }
  }
  push('-'.repeat(width));
  const add = (label: string, value: number): void =>
    push(`${pad(label, width - valueW)}${pad(formatAmount(value), valueW, true)}`);
  add('Net', grn.totals.net_total);
  if (grn.totals.extra_cost_total > 0) add('Extra costs', grn.totals.extra_cost_total);
  add('GRAND TOTAL', grn.totals.grand_total);
  if (grn.notes) {
    push();
    for (const l of wrap(grn.notes, width)) push(l);
  }
  push();
  push(centre('PROTOTYPE - NOT A REAL GRN', width));

  return {
    doc_type: 'GRN',
    doc_id: grn.id,
    doc_no: grn.number,
    kind,
    columns: width,
    title: 'GRN',
    copy_label: null,
    lines,
    prototype: true,
  };
}
