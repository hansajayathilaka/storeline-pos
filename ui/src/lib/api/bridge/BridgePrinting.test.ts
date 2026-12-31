// BridgeTransport tests for F19 printing and printers (slice 4). The printer set-up is composed from
// the backend reads; a preview is of a real document (the backend sample is not reachable from the
// screen shape), with the template the screen names, and nothing is sent to a printer or counted.
import { describe, expect, it } from 'vitest';
import type { DocumentTemplate } from '../generated/DocumentTemplate';
import type { PrintPreviewResponse } from '../generated/PrintPreviewResponse';
import type { PrintPreviewResult } from '../contract/documents';
import type { PrintLogRow, PrinterSetup, DocumentTemplate as UiTemplate } from '../contract/p1';
import { BridgeTransport } from './BridgeTransport';
import {
  FakeBackend,
  backendGrn,
  backendGrnSummary,
  backendPrinter,
  backendSalesInvoice,
  backendSalesSummary,
} from './testing';

function bridge(backend: FakeBackend): BridgeTransport {
  return new BridgeTransport(backend, () => 'req-new');
}

function docTemplate(over: Partial<DocumentTemplate> = {}): DocumentTemplate {
  return {
    id: 4,
    doc_type: 'INVOICE',
    printer_kind: 'DOT_MATRIX',
    name: 'Invoice dot-matrix',
    version: 1,
    source: {},
    is_builtin: true,
    is_default: true,
    ...over,
  };
}

function previewResponse(over: Partial<PrintPreviewResponse> = {}): PrintPreviewResponse {
  return {
    doc_type: 'INVOICE',
    template_id: 4,
    format: 'TEXT',
    content: 'INVOICE INV-000042\nTOTAL 450.00\n',
    pages: 1,
    is_reprint: false,
    copy_no: 1,
    ...over,
  };
}

/** Templates: a dot-matrix invoice (4), a thermal invoice (5) and an A4 invoice (6, an SVG page). */
function templatesBackend(): FakeBackend {
  return new FakeBackend().on('document_templates_list', () => ({
    templates: [
      docTemplate(),
      docTemplate({ id: 5, name: 'Invoice thermal', printer_kind: 'THERMAL', is_default: false }),
      docTemplate({ id: 6, name: 'Invoice A4', printer_kind: 'A4', is_default: false }),
    ],
  }));
}

describe('printers_setup', () => {
  it('composes the set-up from the profiles, the shop-wide map, the templates and the newest posted sample documents', async () => {
    const backend = templatesBackend()
      .on('printer_profiles_list', () => ({ profiles: [backendPrinter()] }))
      .on('document_printer_map_get', () => ({
        entries: [
          { doc_type: 'INVOICE', user_id: null, printer_profile_id: 7, copies: 2 },
          { doc_type: 'INVOICE', user_id: 3, printer_profile_id: 8, copies: 1 },
        ],
      }))
      .on('sales_invoice_search', () => ({
        rows: [backendSalesSummary({ id: 42, status: 'POSTED' })],
      }))
      .on('grn_search', () => ({ rows: [backendGrnSummary({ id: 7 })] }));

    const setup = await bridge(backend).call<unknown, PrinterSetup>('printers_setup', {});

    expect(backend.requestsFor('sales_invoice_search')).toEqual([{ status: 'POSTED', limit: 1 }]);
    expect(backend.requestsFor('grn_search')).toEqual([{ status: 'POSTED', limit: 1 }]);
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
      { doc_type: 'SALES_INVOICE', printer_profile_id: 7, copies: 2 },
    ]);
    expect(setup.templates.map((t) => [t.id, t.doc_type, t.printer_kind])).toEqual([
      [4, 'SALES_INVOICE', 'DOT_MATRIX'],
      [5, 'SALES_INVOICE', 'THERMAL'],
      [6, 'SALES_INVOICE', 'A4'],
    ]);
    expect(setup).toMatchObject({ sample_invoice_id: 42, sample_grn_id: 7 });
  });

  it('with no posted invoice or GRN yet, the samples are null and the screen says there is no sample', async () => {
    const backend = templatesBackend()
      .on('printer_profiles_list', () => ({ profiles: [] }))
      .on('document_printer_map_get', () => ({ entries: [] }))
      .on('sales_invoice_search', () => ({ rows: [] }))
      .on('grn_search', () => ({ rows: [] }));
    const setup = await bridge(backend).call<unknown, PrinterSetup>('printers_setup', {});
    expect(setup).toMatchObject({ sample_invoice_id: null, sample_grn_id: null, mappings: [] });
  });
});

describe('templates_list', () => {
  it('lists the document templates with the screen document names', async () => {
    const out = await bridge(templatesBackend()).call<unknown, UiTemplate[]>('templates_list', {});
    expect(out.map((t) => [t.name, t.doc_type])).toEqual([
      ['Invoice dot-matrix', 'SALES_INVOICE'],
      ['Invoice thermal', 'SALES_INVOICE'],
      ['Invoice A4', 'SALES_INVOICE'],
    ]);
  });
});

describe('print_preview', () => {
  it('previews a posted invoice on the printer kind, with the invoice number, and sends no template when none is named', async () => {
    const backend = new FakeBackend()
      .on('print_preview', () => previewResponse({ content: 'INVOICE INV-000042\nTHERMAL 42\n' }))
      .on('sales_invoice_get', () =>
        backendSalesInvoice({ id: 42, number: 'INV-000042', status: 'POSTED' }),
      );

    const res = await bridge(backend).call<unknown, PrintPreviewResult>('print_preview', {
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      kind: 'THERMAL',
    });

    expect(backend.requestsFor('print_preview')).toEqual([
      { doc_type: 'INVOICE', source: 'DOCUMENT', doc_id: 42, printer_kind: 'THERMAL' },
    ]);
    expect(backend.count('document_templates_list')).toBe(0);
    expect(res).toEqual({
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      doc_no: 'INV-000042',
      kind: 'THERMAL',
      columns: 18,
      title: 'Sales invoice',
      copy_label: null,
      lines: ['INVOICE INV-000042', 'THERMAL 42'],
      prototype: false,
      pdf_base64: null,
    });
  });

  it('a named template decides the printer kind (the backend refuses a template on another kind)', async () => {
    const backend = templatesBackend()
      .on('print_preview', () => previewResponse({ template_id: 5, content: 'THERMAL\n' }))
      .on('sales_invoice_get', () =>
        backendSalesInvoice({ id: 42, number: 'INV-000042', status: 'POSTED' }),
      );

    // The screen sends its own dot-matrix kind; the template is a thermal one.
    const res = await bridge(backend).call<unknown, PrintPreviewResult>('print_preview', {
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      kind: 'DOT_MATRIX',
      template_id: 5,
    });

    expect(backend.requestsFor('print_preview')).toEqual([
      {
        doc_type: 'INVOICE',
        source: 'DOCUMENT',
        doc_id: 42,
        printer_kind: 'THERMAL',
        template_id: 5,
      },
    ]);
    expect(res.kind).toBe('THERMAL');
  });

  it('a GRN preview names the GRN by its number', async () => {
    const backend = new FakeBackend()
      .on('print_preview', () => previewResponse({ doc_type: 'GRN', content: 'GRN text\n' }))
      .on('grn_get', () => backendGrn({ id: 7, number: 'GRN-2026-0007', status: 'POSTED' }));
    const res = await bridge(backend).call<unknown, PrintPreviewResult>('print_preview', {
      doc_type: 'GRN',
      doc_id: 7,
      kind: 'DOT_MATRIX',
    });
    expect(res).toMatchObject({
      doc_type: 'GRN',
      doc_no: 'GRN-2026-0007',
      title: 'Goods received note',
    });
  });

  it('a copy after the first is labelled', async () => {
    const backend = new FakeBackend()
      .on('print_preview', () => previewResponse({ copy_no: 2 }))
      .on('sales_invoice_get', () =>
        backendSalesInvoice({ id: 42, number: 'INV-000042', status: 'POSTED' }),
      );
    const res = await bridge(backend).call<unknown, PrintPreviewResult>('print_preview', {
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      kind: 'DOT_MATRIX',
    });
    expect(res.copy_label).toBe('Copy 2');
  });

  it('an A4 template renders a PDF: the screen shows the PDF file, not text lines (F19-FR-006)', async () => {
    const backend = templatesBackend()
      .on('print_preview', () =>
        previewResponse({ template_id: 6, format: 'PDF', content: 'JVBERi0xLjQK', pages: 2 }),
      )
      .on('sales_invoice_get', () =>
        backendSalesInvoice({ id: 42, number: 'INV-000042', status: 'POSTED' }),
      );
    const res = await bridge(backend).call<unknown, PrintPreviewResult>('print_preview', {
      doc_type: 'SALES_INVOICE',
      doc_id: 42,
      kind: 'DOT_MATRIX',
      template_id: 6,
    });
    expect(res.pdf_base64).toBe('JVBERi0xLjQK');
    expect(res.lines).toEqual([]);
  });

  it('an SVG label page is still refused as NOT_IMPLEMENTED with the reason', async () => {
    const backend = templatesBackend()
      .on('print_preview', () =>
        previewResponse({ template_id: 6, format: 'SVG', content: '<svg/>' }),
      )
      .on('sales_invoice_get', () =>
        backendSalesInvoice({ id: 42, number: 'INV-000042', status: 'POSTED' }),
      );
    const err = await bridge(backend)
      .call('print_preview', {
        doc_type: 'SALES_INVOICE',
        doc_id: 42,
        kind: 'DOT_MATRIX',
        template_id: 6,
      })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_IMPLEMENTED', details: { command: 'print_preview' } });
    expect((err as Error).message).toMatch(/SVG/);
  });

  it('a template that is not set up is NOT_FOUND, and no preview is sent', async () => {
    const backend = templatesBackend();
    const err = await bridge(backend)
      .call('print_preview', {
        doc_type: 'SALES_INVOICE',
        doc_id: 42,
        kind: 'DOT_MATRIX',
        template_id: 99,
      })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_FOUND' });
    expect(backend.count('print_preview')).toBe(0);
  });

  it('a report preview is not wired: NOT_IMPLEMENTED, and nothing is sent', async () => {
    const backend = new FakeBackend();
    const err = await bridge(backend)
      .call('print_preview', { doc_type: 'REPORT', doc_id: 1, kind: 'DOT_MATRIX' })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_IMPLEMENTED', details: { command: 'print_preview' } });
    expect(backend.calls).toHaveLength(0);
  });
});

describe('template_save (F19-FR-007)', () => {
  const saved = (over: Partial<DocumentTemplate> = {}): DocumentTemplate =>
    docTemplate({
      id: 9,
      doc_type: 'INVOICE',
      printer_kind: 'THERMAL',
      name: 'Receipt · 48',
      version: 1,
      source: { columns: 48, show: { cashier: true } },
      is_default: false,
      ...over,
    });

  it('a new template is created with the backend document name and its options, then made default', async () => {
    const backend = new FakeBackend()
      .on('document_templates_create', () => saved())
      .on('document_templates_update', () => saved({ is_default: true, version: 1 }));
    const res = await bridge(backend).call<unknown, UiTemplate>('template_save', {
      id: null,
      doc_type: 'SALES_INVOICE',
      printer_kind: 'THERMAL',
      name: 'Receipt · 48',
      source: { columns: 48, show: { cashier: true } },
      is_default: true,
    });
    expect(backend.requestsFor('document_templates_create')).toEqual([
      {
        client_request_id: 'req-new',
        doc_type: 'INVOICE',
        printer_kind: 'THERMAL',
        name: 'Receipt · 48',
        source: { columns: 48, show: { cashier: true } },
      },
    ]);
    expect(backend.requestsFor('document_templates_update')).toEqual([
      {
        id: 9,
        name: 'Receipt · 48',
        source: { columns: 48, show: { cashier: true } },
        is_default: true,
      },
    ]);
    expect(res).toMatchObject({ id: 9, doc_type: 'SALES_INVOICE', is_default: true });
  });

  it('a change to an existing template is a new version through document_templates_update', async () => {
    const backend = new FakeBackend().on('document_templates_update', () =>
      saved({ id: 12, version: 2, is_default: true }),
    );
    const res = await bridge(backend).call<unknown, UiTemplate>('template_save', {
      id: 9,
      doc_type: 'SALES_INVOICE',
      printer_kind: 'THERMAL',
      name: 'Receipt · 48',
      source: { footer: 'Thank you' },
      is_default: true,
    });
    expect(backend.count('document_templates_create')).toBe(0);
    expect(backend.requestsFor('document_templates_update')[0]).toEqual({
      id: 9,
      name: 'Receipt · 48',
      source: { footer: 'Thank you' },
      is_default: true,
    });
    expect(res.version).toBe(2);
  });
});

describe('print_log_list (F19-FR-009)', () => {
  it('lists the newest prints with the screen document names and the status', async () => {
    const backend = new FakeBackend().on('print_log_list', () => ({
      entries: [
        {
          id: 3,
          doc_type: 'INVOICE',
          doc_id: 42,
          template_id: 5,
          template_version: 2,
          printer_profile_id: 7,
          user_id: 1,
          copy_no: 2,
          is_reprint: true,
          printed_at: '2026-12-15T10:42:00+05:30',
          status: 'FAILED',
          error: 'The print job could not be sent.',
        },
      ],
    }));
    const rows = await bridge(backend).call<unknown, PrintLogRow[]>('print_log_list', {
      doc_type: 'SALES_INVOICE',
      limit: 20,
    });
    expect(backend.requestsFor('print_log_list')).toEqual([{ doc_type: 'INVOICE', limit: 20 }]);
    expect(rows).toEqual([
      expect.objectContaining({
        id: 3,
        doc_type: 'SALES_INVOICE',
        doc_id: 42,
        status: 'FAILED',
        is_reprint: true,
      }),
    ]);
  });
});
