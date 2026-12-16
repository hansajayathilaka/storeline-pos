// BridgeTransport tests for F14 labels (slice 4). A preview reads a label job kept per user, GRN and
// template; a print makes a job of its own. The sheet is the backend render plus the job's lines.
import { describe, expect, it } from 'vitest';
import type { LabelTemplate } from '../generated/LabelTemplate';
import type {
  LabelSheetPreview,
  LabelsPrintResult,
  LabelTemplate as UiTemplate,
} from '../contract/p1';
import { ApiFault } from '../transport';
import { BridgeTransport } from './BridgeTransport';
import { FakeBackend, backendError, backendGrn, backendItem, backendSession } from './testing';

/** A new request id per call, from 1, so the ids a test expects are known. */
function bridge(backend: FakeBackend): BridgeTransport {
  let n = 0;
  return new BridgeTransport(backend, () => `req-${++n}`);
}

function template(over: Partial<LabelTemplate> = {}): LabelTemplate {
  return {
    id: 2,
    name: 'Tag sheet',
    kind: 'DOT_MATRIX',
    layout: { positions_per_sheet: 55, tags_across: 5 },
    version: 1,
    is_builtin: true,
    is_default: true,
    is_active: true,
    row_version: 1,
    ...over,
  };
}

function job(over: Record<string, unknown> = {}) {
  return {
    id: 9,
    created_at: '2026-12-16T09:00:00Z',
    user_id: 1,
    template_id: 2,
    template_name: 'Tag sheet',
    source_type: 'GRN',
    source_id: 7,
    start_position: 1,
    total_labels: 4,
    printed_at: null,
    printer_profile_id: null,
    status: 'DRAFT',
    lines: [{ line_no: 1, item_id: 5, item_code: 'BRK-0005', qty: 4 }],
    ...over,
  };
}

function render(over: Record<string, unknown> = {}) {
  return {
    job_id: 9,
    template_id: 2,
    format: 'TEXT' as const,
    content: 'BRK-0005 | 450.00\n',
    pages: 1,
    start_position: 1,
    used_positions: [1, 2, 3, 4],
    next_position: 5,
    ...over,
  };
}

function labelBackend(): FakeBackend {
  return new FakeBackend()
    .on('auth_session', () => backendSession())
    .on('label_templates_list', () => ({
      templates: [
        template({
          id: 1,
          name: 'A4 price tags',
          kind: 'A4_SHEET',
          is_default: false,
          layout: { rows: 8, columns: 3, barcode: true },
        }),
        template({ id: 2 }),
      ],
    }))
    .on('labels_job_from_grn', () => job())
    .on('labels_preview', () => render())
    .on('grn_get', () =>
      backendGrn({ id: 7, number: 'GRN-2026-0007', supplier_name: 'Lanka Parts' }),
    )
    .on('items_get', (req) => backendItem({ id: req.id, code: 'BRK-0005' }));
}

describe('label_templates_list', () => {
  it('lists the templates with their rows, columns and barcode flag, and sends one backend call', async () => {
    const backend = labelBackend();
    const out = await bridge(backend).call<unknown, UiTemplate[]>('label_templates_list', {});
    expect(out.map((t) => [t.id, t.kind, t.rows, t.columns, t.barcode])).toEqual([
      [1, 'A4_SHEET', 8, 3, true],
      [2, 'DOT_MATRIX', 11, 5, false],
    ]);
    expect(backend.sent()).toEqual(['label_templates_list']);
  });
});

describe('labels_preview_from_grn', () => {
  it('reads the job for this user, GRN and template, then the render and the item lines', async () => {
    const backend = labelBackend();
    const sheet = await bridge(backend).call<unknown, LabelSheetPreview>(
      'labels_preview_from_grn',
      {
        grn_id: 7,
        template_id: 2,
        start_position: 0,
      },
    );

    expect(backend.requestsFor('labels_job_from_grn')).toEqual([
      { client_request_id: 'label-preview-1-7-2', grn_id: 7, template_id: 2 },
    ]);
    // Auto start: no start position is sent, so the backend uses the sheet's next free position.
    expect(backend.requestsFor('labels_preview')).toEqual([{ job_id: 9 }]);
    expect(sheet).toMatchObject({
      grn_id: 7,
      grn_no: 'GRN-2026-0007',
      supplier_name: 'Lanka Parts',
      start_position: 1,
      columns: 5,
      template: { id: 2, name: 'Tag sheet', rows: 11 },
      render: { format: 'TEXT', content: 'BRK-0005 | 450.00\n', pages: 1 },
    });
    expect(sheet.labels).toEqual([
      {
        item_id: 5,
        code: 'BRK-0005',
        description: 'Brake pad, front',
        price: 45000,
        cost: 30000,
        qty: 4,
      },
    ]);
  });

  it('a start position is sent to the backend preview', async () => {
    const backend = labelBackend();
    await bridge(backend).call('labels_preview_from_grn', {
      grn_id: 7,
      template_id: 2,
      start_position: 3,
    });
    expect(backend.requestsFor('labels_preview')).toEqual([{ job_id: 9, start_position: 3 }]);
  });

  it('without a template it takes the default one', async () => {
    const backend = labelBackend();
    await bridge(backend).call('labels_preview_from_grn', { grn_id: 7 });
    expect(backend.requestsFor('labels_job_from_grn')).toEqual([
      { client_request_id: 'label-preview-1-7-2', grn_id: 7, template_id: 2 },
    ]);
  });

  it('a template that is not set up is NOT_FOUND, and no job is made', async () => {
    const backend = labelBackend();
    const err = await bridge(backend)
      .call('labels_preview_from_grn', { grn_id: 7, template_id: 99 })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({ code: 'NOT_FOUND' });
    expect(backend.count('labels_job_from_grn')).toBe(0);
  });

  it('a GRN with no label quantities is refused by the backend when the job is made, and nothing is previewed', async () => {
    const backend = labelBackend().on('labels_job_from_grn', () => {
      throw backendError('VALIDATION', 'Choose at least one label to print', { field: 'lines' });
    });
    const err = await bridge(backend)
      .call('labels_preview_from_grn', { grn_id: 7, template_id: 2 })
      .catch((e: unknown) => e);
    expect(err).toMatchObject({
      code: 'VALIDATION',
      message: 'Choose at least one label to print',
    });
    expect(backend.count('labels_preview')).toBe(0);
  });
});

describe('labels_print', () => {
  it('makes a fresh job with its own request id, then prints it: each print is a record of its own', async () => {
    const backend = labelBackend().on('labels_print', () => ({
      job: job({ printed_at: '2026-12-16T09:05:00Z', status: 'PRINTED' }),
      printed_labels: 4,
      pages: 1,
      next_position: 5,
    }));
    const res = await bridge(backend).call<unknown, LabelsPrintResult>('labels_print', {
      grn_id: 7,
      template_id: 2,
      start_position: 0,
    });

    expect(backend.requestsFor('labels_job_from_grn')).toEqual([
      { client_request_id: 'req-1', grn_id: 7, template_id: 2 },
    ]);
    // No start position unless one is given: the backend starts at the sheet's next position.
    expect(backend.requestsFor('labels_print')).toEqual([
      { client_request_id: 'req-2', job_id: 9 },
    ]);
    expect(res).toEqual({ job_id: 9, printed_labels: 4, printed_at: '2026-12-16T09:05:00Z' });
  });

  it('a start position is passed on to the print', async () => {
    const backend = labelBackend().on('labels_print', () => ({
      job: job({ printed_at: '2026-12-16T09:05:00Z' }),
      printed_labels: 4,
      pages: 1,
      next_position: 9,
    }));
    await bridge(backend).call('labels_print', { grn_id: 7, template_id: 2, start_position: 4 });
    expect(backend.requestsFor('labels_print')[0]).toMatchObject({ job_id: 9, start_position: 4 });
  });

  it('a delivery failure reaches the screen with the backend error, and the job stays unprinted', async () => {
    const backend = labelBackend().on('labels_print', () => {
      throw backendError('INTERNAL', 'The print output could not be written.');
    });
    const err = await bridge(backend)
      .call('labels_print', { grn_id: 7, template_id: 2, start_position: 0 })
      .catch((e: unknown) => e);
    expect(err).toBeInstanceOf(ApiFault);
    expect(err).toMatchObject({
      code: 'INTERNAL',
      message: 'The print output could not be written.',
    });
  });
});
