import type { DocumentPrinterMap, DocumentTemplate, PrinterSetup } from '../../types';
import { requirePermission, type HandlerTable } from './context';

const MAPPINGS: DocumentPrinterMap[] = [
  { doc_type: 'SALES_INVOICE', printer_profile_id: 1, copies: 1 },
  { doc_type: 'SALES_RETURN', printer_profile_id: 1, copies: 1 },
  { doc_type: 'QUOTATION', printer_profile_id: 3, copies: 1 },
  { doc_type: 'GRN', printer_profile_id: 3, copies: 1 },
  { doc_type: 'RECEIPT', printer_profile_id: 2, copies: 1 },
  { doc_type: 'COMMISSION_PAYMENT', printer_profile_id: 3, copies: 1 },
  { doc_type: 'BANK_DEPOSIT', printer_profile_id: 3, copies: 1 },
  { doc_type: 'LABELS', printer_profile_id: 1, copies: 1 },
];

const TEMPLATES: DocumentTemplate[] = [
  {
    id: 1,
    doc_type: 'SALES_INVOICE',
    printer_kind: 'DOT_MATRIX',
    name: 'Invoice · 100-column dot-matrix',
    version: 3,
    is_default: true,
  },
  {
    id: 2,
    doc_type: 'SALES_INVOICE',
    printer_kind: 'THERMAL',
    name: 'Receipt · thermal 80 mm',
    version: 2,
    is_default: false,
  },
  {
    id: 3,
    doc_type: 'SALES_INVOICE',
    printer_kind: 'A4',
    name: 'Tax invoice · A4',
    version: 1,
    is_default: false,
  },
  {
    id: 4,
    doc_type: 'GRN',
    printer_kind: 'A4',
    name: 'Goods received note · A4',
    version: 2,
    is_default: true,
  },
  {
    id: 5,
    doc_type: 'SALES_RETURN',
    printer_kind: 'DOT_MATRIX',
    name: 'Credit note · dot-matrix',
    version: 1,
    is_default: true,
  },
  {
    id: 6,
    doc_type: 'BANK_DEPOSIT',
    printer_kind: 'A4',
    name: 'Bank deposit slip',
    version: 1,
    is_default: true,
  },
];

export const printerHandlers: HandlerTable = {
  printers_setup(ctx) {
    requirePermission(ctx, 'settings.*');
    const invoice = ctx.db.sales_invoices
      .filter((i) => i.status === 'POSTED')
      .slice()
      .sort((a, b) => b.id - a.id)[0];
    const grn = ctx.db.grns
      .filter((g) => g.status === 'POSTED')
      .slice()
      .sort((a, b) => b.id - a.id)[0];
    const setup: PrinterSetup = {
      profiles: structuredClone(ctx.db.printer_profiles),
      mappings: structuredClone(MAPPINGS),
      templates: structuredClone(TEMPLATES),
      sample_invoice_id: invoice?.id ?? null,
      sample_grn_id: grn?.id ?? null,
    };
    return setup;
  },

  templates_list(ctx) {
    requirePermission(ctx, 'settings.*');
    return structuredClone(TEMPLATES);
  },
};
