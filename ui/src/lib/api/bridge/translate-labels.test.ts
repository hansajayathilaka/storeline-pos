// Pure translations for F14 labels: template rows and columns from the layout, the item lines of a
// sheet, the render, the preview's request id and the print result.
import { describe, expect, it } from 'vitest';
import type { LabelTemplate } from '../generated/LabelTemplate';
import type { LabelJobLine } from '../generated/LabelJobLine';
import type { LabelPrintResponse } from '../generated/LabelPrintResponse';
import type { Item } from '../generated/Item';
import {
  labelItemFromBackend,
  labelTemplateFromBackend,
  labelsPrintFromBackend,
  pickTemplate,
  previewRequestId,
  renderFromBackend,
} from './translate-labels';
import { backendItem } from './testing';
import { labelCountToBackend, labelQtyFromBackend } from './translate-purchasing';

function template(over: Partial<LabelTemplate> = {}): LabelTemplate {
  return {
    id: 1,
    name: 'Tag sheet',
    kind: 'DOT_MATRIX',
    layout: {},
    version: 1,
    is_builtin: true,
    is_default: true,
    is_active: true,
    row_version: 1,
    ...over,
  };
}

describe('labelTemplateFromBackend', () => {
  it('a dot-matrix tag sheet is tags_across wide and holds positions_per_sheet over that width', () => {
    const t = labelTemplateFromBackend(
      template({ layout: { positions_per_sheet: 55, tags_across: 5 } }),
    );
    expect(t).toEqual({
      id: 1,
      name: 'Tag sheet',
      kind: 'DOT_MATRIX',
      rows: 11,
      columns: 5,
      barcode: false,
      is_default: true,
      layout: { positions_per_sheet: 55, tags_across: 5 },
      version: 1,
    });
  });

  it('a dot-matrix template is text only, even when its layout asks for a barcode (F14-BR-003)', () => {
    const t = labelTemplateFromBackend(template({ layout: { barcode: true } }));
    expect(t.barcode).toBe(false);
  });

  it('an A4 sheet reads rows, columns and the barcode flag from its layout, with the renderer defaults', () => {
    const set = labelTemplateFromBackend(
      template({
        kind: 'A4_SHEET',
        name: 'A4 price tags',
        layout: { rows: 10, columns: 4, barcode: true },
      }),
    );
    expect(set).toMatchObject({ kind: 'A4_SHEET', rows: 10, columns: 4, barcode: true });

    const dflt = labelTemplateFromBackend(template({ kind: 'A4_SHEET', layout: {} }));
    expect(dflt).toMatchObject({ rows: 8, columns: 3, barcode: false });
  });

  it('a thermal roll is one column', () => {
    const roll = labelTemplateFromBackend(
      template({ kind: 'THERMAL', name: 'Roll', layout: { barcode: true } }),
    );
    expect(roll).toMatchObject({ kind: 'THERMAL', rows: 1, columns: 1, barcode: true });
  });
});

describe('pickTemplate', () => {
  const list = [
    template({ id: 1, is_default: false }),
    template({ id: 2, is_default: true }),
    template({ id: 3, is_default: false }),
  ];

  it('returns the template named by id', () => {
    expect(pickTemplate(list, 3)?.id).toBe(3);
  });

  it('returns undefined for an id that is not set up', () => {
    expect(pickTemplate(list, 99)).toBeUndefined();
  });

  it('without an id, takes the default, else the first', () => {
    expect(pickTemplate(list, undefined)?.id).toBe(2);
    expect(pickTemplate([template({ id: 5, is_default: false })], undefined)?.id).toBe(5);
    expect(pickTemplate([], undefined)).toBeUndefined();
  });
});

describe('labelItemFromBackend', () => {
  const line: LabelJobLine = { line_no: 1, item_id: 5, item_code: 'BRK-0005', qty: 4 };

  it('takes the code and quantity from the job line, the description and price from the item', () => {
    const item: Item = backendItem();
    const out = labelItemFromBackend(line, item);
    expect(out).toEqual({
      item_id: 5,
      code: 'BRK-0005',
      description: 'Brake pad, front',
      price: 45000,
      cost: 30000,
      qty: 4,
    });
    // The backend gives no price code or barcode for a line: the sheet does not invent them.
    expect(out).not.toHaveProperty('price_code');
    expect(out).not.toHaveProperty('barcode');
  });

  it('a cost the backend hides (no items.view_cost) reads as null, not 0', () => {
    const item = backendItem({ last_cost: null });
    expect(labelItemFromBackend(line, item).cost).toBeNull();
  });
});

describe('renderFromBackend and labelsPrintFromBackend', () => {
  it('keeps the format, the content and the page count of the backend render', () => {
    expect(
      renderFromBackend({
        job_id: 1,
        template_id: 1,
        format: 'TEXT',
        content: 'line\n',
        pages: 2,
        start_position: 1,
        used_positions: [1],
        next_position: 2,
      }),
    ).toEqual({ format: 'TEXT', content: 'line\n', pages: 2 });
  });

  it('a print reads the job id, the labels printed and the job print time', () => {
    const res = {
      job: {
        id: 9,
        created_at: '2026-12-16T09:00:00Z',
        user_id: 1,
        template_id: 1,
        template_name: 'Tag sheet',
        source_type: 'GRN',
        source_id: 7,
        start_position: 1,
        total_labels: 6,
        printed_at: '2026-12-16T09:05:00Z',
        printer_profile_id: null,
        status: 'PRINTED',
        lines: [],
      },
      printed_labels: 6,
      pages: 1,
      next_position: 7,
    } as LabelPrintResponse;
    expect(labelsPrintFromBackend(res, 'now')).toEqual({
      job_id: 9,
      printed_labels: 6,
      printed_at: '2026-12-16T09:05:00Z',
    });
  });

  it('a job without a print time takes the time of the call', () => {
    const res = {
      job: { id: 3, printed_at: null },
      printed_labels: 1,
      pages: 1,
      next_position: 2,
    } as unknown as LabelPrintResponse;
    expect(labelsPrintFromBackend(res, '2026-12-16T10:00:00Z').printed_at).toBe(
      '2026-12-16T10:00:00Z',
    );
  });
});

describe('previewRequestId', () => {
  it('is one id per user, source and template, within the 64-character limit', () => {
    const grn = { kind: 'GRN', id: 7 } as const;
    expect(previewRequestId(1, grn, 2)).toBe('label-preview-1-grn-7-2');
    expect(previewRequestId(1, grn, 2)).not.toBe(previewRequestId(2, grn, 2));
    expect(previewRequestId(1, grn, 2)).not.toBe(previewRequestId(1, { kind: 'GRN', id: 8 }, 2));
    expect(previewRequestId(1, { kind: 'STOCK_COUNT', id: 7 }, 2)).not.toBe(
      previewRequestId(1, grn, 2),
    );
    expect(
      previewRequestId(1, { kind: 'PRICE_CHANGE', from: '2026-12-01', to: '2026-12-31' }, 2),
    ).not.toBe(
      previewRequestId(1, { kind: 'PRICE_CHANGE', from: '2026-12-01', to: '2026-12-30' }, 2),
    );
    expect(
      previewRequestId(123456, { kind: 'ITEM', id: 987654321, qty: 3 }, 99).length,
    ).toBeLessThanOrEqual(64);
  });
});

describe('GRN label quantities (F13-FR-002): screens in thousandths, backend in whole labels', () => {
  it('a screen quantity of labels goes to the backend as a count, rounded up; none stays none', () => {
    expect(labelCountToBackend(2000)).toBe(2);
    expect(labelCountToBackend(2500)).toBe(3);
    expect(labelCountToBackend(1)).toBe(1);
    expect(labelCountToBackend(0)).toBe(0);
    expect(labelQtyFromBackend(3)).toBe(3000);
    expect(labelQtyFromBackend(labelCountToBackend(2000))).toBe(2000);
  });
});
