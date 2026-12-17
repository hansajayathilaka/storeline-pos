import type {
  DocumentPrinterMap,
  DocumentTemplate,
  PrintLogRow,
  PrinterSetup,
  TemplateSaveRequest,
} from '../../types';
import { fail, requirePermission, type HandlerTable } from './context';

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

/** The demo print log (F19-FR-009), newest first. */
const PRINT_LOG: PrintLogRow[] = [
  {
    id: 2,
    doc_type: 'SALES_INVOICE',
    doc_id: 1,
    template_id: 1,
    template_version: 3,
    printer_profile_id: 1,
    user_id: 1,
    copy_no: 2,
    is_reprint: true,
    printed_at: '2026-12-15T10:42:00+05:30',
    status: 'OK',
    error: null,
  },
  {
    id: 1,
    doc_type: 'GRN',
    doc_id: 1,
    template_id: 4,
    template_version: 2,
    printer_profile_id: 3,
    user_id: 1,
    copy_no: 1,
    is_reprint: false,
    printed_at: '2026-12-15T09:10:00+05:30',
    status: 'FAILED',
    error: 'The print job could not be sent. Check the printer and try again.',
  },
];

function clearDefault(docType: string, kind: string): void {
  for (const t of TEMPLATES) {
    if (t.doc_type === docType && t.printer_kind === kind) t.is_default = false;
  }
}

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

  template_save(ctx, req: TemplateSaveRequest) {
    requirePermission(ctx, 'settings.*');
    const name = req.name.trim();
    if (name === '' || name.length > 60) {
      fail('VALIDATION', 'A template name is 1 to 60 characters', { field: 'name' });
    }
    const family = TEMPLATES.filter(
      (t) => t.doc_type === req.doc_type && t.printer_kind === req.printer_kind && t.name === name,
    );
    if (req.id === null) {
      if (family.length > 0) {
        fail('CONFLICT', 'A template with this name already exists');
      }
      const next = Math.max(0, ...TEMPLATES.map((t) => t.id)) + 1;
      const created: DocumentTemplate = {
        id: next,
        doc_type: req.doc_type,
        printer_kind: req.printer_kind,
        name,
        version: 1,
        is_default: req.is_default,
        is_builtin: false,
        source: structuredClone(req.source),
      };
      if (req.is_default) clearDefault(req.doc_type, req.printer_kind);
      TEMPLATES.push(created);
      return structuredClone(created);
    }
    const before = TEMPLATES.find((t) => t.id === req.id);
    if (!before) fail('NOT_FOUND', 'Template not found');
    if (before.is_default && !req.is_default) {
      fail('VALIDATION', 'Choose another template as the default instead', {
        field: 'is_default',
      });
    }
    // A saved change is a new version of the family (F19-FR-007).
    const sameFamily = TEMPLATES.filter(
      (t) =>
        t.doc_type === before.doc_type && t.printer_kind === before.printer_kind && t.name === name,
    );
    const version = Math.max(0, ...sameFamily.map((t) => t.version)) + 1;
    if (req.is_default) clearDefault(before.doc_type, before.printer_kind);
    const next: DocumentTemplate = {
      ...before,
      id: Math.max(0, ...TEMPLATES.map((t) => t.id)) + 1,
      name,
      version,
      is_default: req.is_default,
      source: structuredClone(req.source),
    };
    TEMPLATES.push(next);
    return structuredClone(next);
  },

  print_log_list(ctx, req: { doc_type?: string; doc_id?: number; limit?: number }) {
    requirePermission(ctx, 'settings.*');
    return PRINT_LOG.filter(
      (r) =>
        (req.doc_type === undefined || r.doc_type === req.doc_type) &&
        (req.doc_id === undefined || r.doc_id === req.doc_id),
    )
      .slice(0, req.limit ?? 50)
      .map((r) => structuredClone(r));
  },
};
