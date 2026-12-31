// Pure translations for F19 printing and F02 printers: the printer set-up (profiles, the document →
// printer map, the templates and a sample document per type), the template list, and print preview.
// The backend names the sales invoice `INVOICE`; the screens use `SALES_INVOICE`. The routes make the
// calls; these functions only read and build shapes.
import type { BackendRequest, BackendResponse } from './backend';
import { bridgeFault, notImplemented } from './backend';
import type { DocType } from '../generated/DocType';
import type { PrinterKind } from '../generated/PrinterKind';
import type { PrintDocType, PrintKind, PrintPreviewResult } from '../contract/documents';
import type {
  DocumentPrinterMap,
  DocumentTemplate,
  DocumentTemplateSource,
  PrintLogRow,
  PrinterSetup,
  TemplateSaveRequest,
} from '../contract/p1';
import type { PrinterProfile } from '../contract/settings';
import { printerProfileFromBackend } from './translate-admin';

type BTemplate = BackendResponse<'document_templates_list'>['templates'][number];
type BMapEntry = BackendResponse<'document_printer_map_get'>['entries'][number];
type BProfile = BackendResponse<'printer_profiles_list'>['profiles'][number];
type BPreview = BackendResponse<'print_preview'>;
type BLog = BackendResponse<'print_log_list'>['entries'][number];

/** The backend document type name for each screen name (only the two the screens print). */
const BACKEND_DOC: Partial<Record<PrintDocType, DocType>> = {
  SALES_INVOICE: 'INVOICE',
  GRN: 'GRN',
  QUOTATION: 'QUOTATION',
  RECEIPT: 'RECEIPT',
  SUPPLIER_PAYMENT: 'SUPPLIER_PAYMENT',
  PURCHASE_RETURN: 'PURCHASE_RETURN',
  GL_VOUCHER: 'GL_VOUCHER',
  GL_JOURNAL: 'GL_JOURNAL',
};

const TITLES: Partial<Record<PrintDocType, string>> = {
  SALES_INVOICE: 'Sales invoice',
  GRN: 'Goods received note',
  QUOTATION: 'Quotation',
  RECEIPT: 'Receipt',
  SUPPLIER_PAYMENT: 'Supplier payment',
  PURCHASE_RETURN: 'Purchase return',
  GL_VOUCHER: 'Voucher',
  GL_JOURNAL: 'Journal entry',
};

/** A backend document type name as the screens name it. */
export function docTypeFromBackend(doc: string): string {
  return doc === 'INVOICE' ? 'SALES_INVOICE' : doc;
}

/** The backend document type for a screen document type; `null` for a type the backend preview does not take. */
export function docTypeToBackend(doc: PrintDocType): DocType | null {
  return BACKEND_DOC[doc] ?? null;
}

export function printerProfilesFromBackend(profiles: BProfile[]): PrinterProfile[] {
  return profiles.map(printerProfileFromBackend);
}

/**
 * The document → printer map as the screen shows it: the shop-wide defaults only (a user's override
 * is not in the screen's list).
 */
export function mappingsFromBackend(entries: BMapEntry[]): DocumentPrinterMap[] {
  return entries
    .filter((e) => e.user_id === null)
    .map((e) => ({
      doc_type: docTypeFromBackend(e.doc_type),
      printer_profile_id: e.printer_profile_id,
      copies: e.copies,
    }));
}

export function templateFromBackend(t: BTemplate): DocumentTemplate {
  return {
    id: t.id,
    doc_type: docTypeFromBackend(t.doc_type),
    printer_kind: t.printer_kind,
    name: t.name,
    version: t.version,
    is_default: t.is_default,
    is_builtin: t.is_builtin,
    source: t.source as DocumentTemplateSource,
  };
}

/** The backend document type name for a screen document type (`SALES_INVOICE` is `INVOICE`). */
export function docTypeToBackendName(doc: string): string {
  return doc === 'SALES_INVOICE' ? 'INVOICE' : doc;
}

/**
 * A template save as the backend takes it: a new family (`document_templates_create`) without an id,
 * a new version (`document_templates_update`) with one. The default flag is set by the update.
 */
export function templateCreateToBackend(
  req: TemplateSaveRequest,
  clientRequestId: string,
): BackendRequest<'document_templates_create'> {
  return {
    client_request_id: clientRequestId,
    doc_type: docTypeToBackendName(req.doc_type) as DocType,
    printer_kind: req.printer_kind as PrinterKind,
    name: req.name,
    source: req.source as unknown as BackendRequest<'document_templates_create'>['source'],
  };
}

export function templateUpdateToBackend(
  req: TemplateSaveRequest & { id: number },
): BackendRequest<'document_templates_update'> {
  return {
    id: req.id,
    name: req.name,
    source: req.source as unknown as BackendRequest<'document_templates_update'>['source'],
    is_default: req.is_default,
  };
}

/** The print log as the screen shows it, newest first (F19-FR-009). */
export function printLogFromBackend(entries: BLog[]): PrintLogRow[] {
  return entries.map((e) => ({
    id: e.id,
    doc_type: docTypeFromBackend(e.doc_type),
    doc_id: e.doc_id,
    template_id: e.template_id,
    template_version: e.template_version,
    printer_profile_id: e.printer_profile_id,
    user_id: e.user_id,
    copy_no: e.copy_no,
    is_reprint: e.is_reprint,
    printed_at: e.printed_at,
    status: e.status,
    error: e.error,
  }));
}

/**
 * The printer set-up the screen shows. The sample documents are the newest posted invoice and GRN
 * (a sample preview needs a real document; `null` when there is none yet).
 */
export function printerSetupFromBackend(input: {
  profiles: BProfile[];
  mappings: BMapEntry[];
  templates: BTemplate[];
  sampleInvoiceId: number | null;
  sampleGrnId: number | null;
}): PrinterSetup {
  return {
    profiles: printerProfilesFromBackend(input.profiles),
    mappings: mappingsFromBackend(input.mappings),
    templates: input.templates.map(templateFromBackend),
    sample_invoice_id: input.sampleInvoiceId,
    sample_grn_id: input.sampleGrnId,
  };
}

/** The screen's print kind as the backend printer kind. A dot-matrix printer is the default. */
export function printerKindFor(kind: PrintKind | undefined): PrinterKind {
  return kind === 'THERMAL' ? 'THERMAL' : 'DOT_MATRIX';
}

/** The print kind a result is labelled with: a text template is dot-matrix or thermal only. */
function printKindOf(kind: PrinterKind): PrintKind {
  return kind === 'THERMAL' ? 'THERMAL' : 'DOT_MATRIX';
}

/** `print_preview` for a posted or draft document: the template named, or the default for the kind. */
export function printPreviewToBackend(
  doc: DocType,
  docId: number,
  kind: PrinterKind,
  templateId: number | undefined,
): BackendRequest<'print_preview'> {
  return {
    doc_type: doc,
    source: 'DOCUMENT',
    doc_id: docId,
    printer_kind: kind,
    ...(templateId !== undefined ? { template_id: templateId } : {}),
  };
}

/**
 * The preview as the screen shows it: lines of text. An SVG page (A4 and A5 templates) has no text
 * view yet, so it is refused rather than shown as markup.
 */
export function printPreviewFromBackend(
  res: BPreview,
  input: { docType: PrintDocType; docId: number; docNo: string; kind: PrinterKind },
): PrintPreviewResult {
  if (res.format === 'SVG') {
    throw notImplemented(
      'print_preview',
      'F19 print preview: this label sheet is an SVG page, which the screen cannot show. Preview a document template instead.',
    );
  }
  const title = TITLES[input.docType];
  if (title === undefined) {
    throw bridgeFault('VALIDATION', `The document type ${input.docType} has no print preview.`, {
      field: 'doc_type',
    });
  }
  const base = {
    doc_type: input.docType,
    doc_id: input.docId,
    doc_no: input.docNo,
    kind: printKindOf(input.kind),
    title,
    copy_label: res.copy_no > 1 ? `Copy ${res.copy_no}` : null,
    prototype: false,
  };
  // An A4 or A5 document is a PDF file: the screen shows it as a PDF, not as text lines.
  if (res.format === 'PDF') {
    return { ...base, columns: 0, lines: [], pdf_base64: res.content };
  }
  const lines = res.content.replace(/\r?\n$/, '').split('\n');
  return {
    ...base,
    columns: lines.reduce((widest, l) => Math.max(widest, l.length), 0),
    lines,
    pdf_base64: null,
  };
}

/**
 * A posted GL document (F16 voucher or journal entry, F19 `gl_voucher_print` / `gl_journal_print`):
 * the backend renders plain text, one copy per print, so the preview shows its lines as they are.
 */
export function glTextPreview(
  doc: { content: string; copy_no: number },
  input: { docType: 'GL_VOUCHER' | 'GL_JOURNAL'; docId: number; docNo: string; kind: PrintKind },
): PrintPreviewResult {
  const lines = doc.content.replace(/\r?\n$/, '').split('\n');
  return {
    doc_type: input.docType,
    doc_id: input.docId,
    doc_no: input.docNo,
    kind: input.kind,
    columns: lines.reduce((widest, l) => Math.max(widest, l.length), 0),
    title: TITLES[input.docType] ?? input.docType,
    copy_label: doc.copy_no > 1 ? `Copy ${doc.copy_no}` : null,
    lines,
    prototype: false,
  };
}
