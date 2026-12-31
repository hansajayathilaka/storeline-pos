// Pure translations for F19 printing and F02 printers: document type names, the printer set-up, the
// template list and the print preview as lines of text.
import { describe, expect, it } from 'vitest';
import type { DocumentTemplate } from '../generated/DocumentTemplate';
import type { PrintPreviewResponse } from '../generated/PrintPreviewResponse';
import type { DocumentPrinterMapEntry } from '../generated/DocumentPrinterMapEntry';
import { ApiFault } from '../transport';
import {
  docTypeFromBackend,
  docTypeToBackend,
  mappingsFromBackend,
  printPreviewFromBackend,
  printPreviewToBackend,
  printerKindFor,
  printerSetupFromBackend,
  templateFromBackend,
} from './translate-printing';
import { backendPrinter } from './testing';

function docTemplate(over: Partial<DocumentTemplate> = {}): DocumentTemplate {
  return {
    id: 4,
    doc_type: 'INVOICE',
    printer_kind: 'DOT_MATRIX',
    name: 'Invoice dot-matrix',
    version: 2,
    source: {},
    is_builtin: true,
    is_default: true,
    ...over,
  };
}

function preview(over: Partial<PrintPreviewResponse> = {}): PrintPreviewResponse {
  return {
    doc_type: 'INVOICE',
    template_id: 4,
    format: 'TEXT',
    content: 'Buddhika Motors\nTOTAL 450.00\n',
    pages: 1,
    is_reprint: false,
    copy_no: 1,
    ...over,
  };
}

describe('document type names', () => {
  it('the sales invoice is INVOICE in the backend and SALES_INVOICE on the screens', () => {
    expect(docTypeFromBackend('INVOICE')).toBe('SALES_INVOICE');
    expect(docTypeFromBackend('GRN')).toBe('GRN');
    expect(docTypeToBackend('SALES_INVOICE')).toBe('INVOICE');
    expect(docTypeToBackend('GRN')).toBe('GRN');
  });

  it('the text documents previewed before F8 keep their backend name', () => {
    for (const doc of ['QUOTATION', 'RECEIPT', 'SUPPLIER_PAYMENT', 'PURCHASE_RETURN'] as const) {
      expect(docTypeToBackend(doc)).toBe(doc);
    }
  });

  it('a report has no backend preview: null', () => {
    expect(docTypeToBackend('REPORT')).toBeNull();
  });
});

describe('printer set-up parts', () => {
  it('the document map keeps the shop-wide defaults only, with the screen names', () => {
    const entries: DocumentPrinterMapEntry[] = [
      { doc_type: 'INVOICE', user_id: null, printer_profile_id: 7, copies: 2 },
      { doc_type: 'INVOICE', user_id: 3, printer_profile_id: 8, copies: 1 },
      { doc_type: 'GRN', user_id: null, printer_profile_id: 9, copies: 1 },
    ];
    expect(mappingsFromBackend(entries)).toEqual([
      { doc_type: 'SALES_INVOICE', printer_profile_id: 7, copies: 2 },
      { doc_type: 'GRN', printer_profile_id: 9, copies: 1 },
    ]);
  });

  it('a template keeps its kind, version and default flag, with the screen document name', () => {
    expect(templateFromBackend(docTemplate())).toEqual({
      id: 4,
      doc_type: 'SALES_INVOICE',
      printer_kind: 'DOT_MATRIX',
      name: 'Invoice dot-matrix',
      version: 2,
      is_default: true,
      is_builtin: true,
      source: {},
    });
  });

  it('the set-up joins profiles, mappings, templates and the sample documents', () => {
    const setup = printerSetupFromBackend({
      profiles: [{ ...backendPrinter(), kind: 'DOT_MATRIX' }],
      mappings: [{ doc_type: 'INVOICE', user_id: null, printer_profile_id: 7, copies: 1 }],
      templates: [docTemplate()],
      sampleInvoiceId: 42,
      sampleGrnId: null,
    });
    expect(setup.profiles).toEqual([
      {
        id: 7,
        name: 'Counter dot matrix',
        kind: 'DOT_MATRIX',
        columns: 80,
        is_default: true,
        details: expect.objectContaining({ is_active: true }),
      },
    ]);
    expect(setup.mappings).toEqual([
      { doc_type: 'SALES_INVOICE', printer_profile_id: 7, copies: 1 },
    ]);
    expect(setup.templates[0]?.doc_type).toBe('SALES_INVOICE');
    expect(setup).toMatchObject({ sample_invoice_id: 42, sample_grn_id: null });
  });

  it('the screen kind is dot-matrix unless it is thermal', () => {
    expect(printerKindFor(undefined)).toBe('DOT_MATRIX');
    expect(printerKindFor('DOT_MATRIX')).toBe('DOT_MATRIX');
    expect(printerKindFor('THERMAL')).toBe('THERMAL');
  });
});

describe('printPreviewToBackend', () => {
  it('asks for the document (not the sample) on the printer kind, with the template only when one is named', () => {
    expect(printPreviewToBackend('INVOICE', 42, 'THERMAL', undefined)).toEqual({
      doc_type: 'INVOICE',
      source: 'DOCUMENT',
      doc_id: 42,
      printer_kind: 'THERMAL',
    });
    expect(printPreviewToBackend('GRN', 7, 'DOT_MATRIX', 4)).toEqual({
      doc_type: 'GRN',
      source: 'DOCUMENT',
      doc_id: 7,
      printer_kind: 'DOT_MATRIX',
      template_id: 4,
    });
  });
});

describe('printPreviewFromBackend', () => {
  it('splits the text into lines, drops the final newline and measures the widest line', () => {
    const out = printPreviewFromBackend(preview(), {
      docType: 'SALES_INVOICE',
      docId: 42,
      docNo: 'INV-000042',
      kind: 'DOT_MATRIX',
    });
    expect(out).toEqual({
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      doc_no: 'INV-000042',
      kind: 'DOT_MATRIX',
      columns: 15,
      title: 'Sales invoice',
      copy_label: null,
      lines: ['Buddhika Motors', 'TOTAL 450.00'],
      prototype: false,
      pdf_base64: null,
    });
  });

  it('a copy after the first is labelled, and a GRN has its own title', () => {
    const out = printPreviewFromBackend(preview({ copy_no: 2, content: 'GRN text' }), {
      docType: 'GRN',
      docId: 7,
      docNo: 'GRN-2026-0007',
      kind: 'THERMAL',
    });
    expect(out).toMatchObject({
      title: 'Goods received note',
      copy_label: 'Copy 2',
      kind: 'THERMAL',
    });
  });

  it('an SVG page is refused with NOT_IMPLEMENTED: the screen cannot show it yet', () => {
    let caught: unknown;
    try {
      printPreviewFromBackend(preview({ format: 'SVG', content: '<svg/>' }), {
        docType: 'SALES_INVOICE',
        docId: 42,
        docNo: '',
        kind: 'DOT_MATRIX',
      });
    } catch (e) {
      caught = e;
    }
    expect(caught).toBeInstanceOf(ApiFault);
    expect(caught).toMatchObject({
      code: 'NOT_IMPLEMENTED',
      details: { command: 'print_preview' },
    });
    expect((caught as ApiFault).message).toMatch(/SVG/);
  });
});
