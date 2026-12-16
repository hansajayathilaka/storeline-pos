// The template editor's form logic (F14-FR-012): the layout keys each kind sends, the client checks,
// and the source choice the labels screen builds its request from.
import { describe, expect, it } from 'vitest';
import type { LabelTemplate } from '../../lib/api/types';
import {
  type TemplateForm,
  formFromTemplate,
  formProblems,
  layoutFromForm,
} from './labels.template';
import { LabelsState } from './labels.state.svelte';

function tpl(over: Partial<LabelTemplate> = {}): LabelTemplate {
  return {
    id: 2,
    name: 'A4 price tags',
    kind: 'A4_SHEET',
    rows: 8,
    columns: 3,
    barcode: true,
    is_default: false,
    layout: { rows: 8, columns: 3, barcode: true, fields: ['code', 'barcode'] },
    version: 3,
    ...over,
  };
}

function form(over: Partial<TemplateForm> = {}): TemplateForm {
  return { ...formFromTemplate(tpl()), ...over };
}

describe('formFromTemplate', () => {
  it('reads the stored layout, defaulting the keys it does not hold', () => {
    const f = formFromTemplate(tpl());
    expect(f).toMatchObject({
      name: 'A4 price tags',
      kind: 'A4_SHEET',
      rows: 8,
      columns: 3,
      labelWidthMm: 60,
      labelHeightMm: 35,
      margins: [15, 15, 15, 15],
      fields: ['code', 'barcode'],
    });
  });

  it('a new template starts from the kind the user picked, with the renderer defaults', () => {
    const f = formFromTemplate(null, 'THERMAL');
    expect(f).toMatchObject({ name: '', kind: 'THERMAL', widthChars: 42, is_default: false });
    expect(f.fields).toEqual(['code', 'description', 'selling_price', 'barcode']);
  });
});

describe('layoutFromForm', () => {
  it('sends only the keys the kind reads, and the barcode flag follows the barcode field', () => {
    const a4 = layoutFromForm(form({ fields: ['code', 'selling_price'] }));
    expect(Object.keys(a4).sort()).toEqual(
      [
        'barcode',
        'columns',
        'fields',
        'label_height_mm',
        'label_width_mm',
        'margins_mm',
        'rows',
      ].sort(),
    );
    expect(a4.barcode).toBe(false);

    const withBarcode = layoutFromForm(form({ fields: ['code', 'barcode'] }));
    expect(withBarcode.barcode).toBe(true);
  });

  it('a dot-matrix tag sheet sends its tag keys and no fields or barcode', () => {
    const dot = layoutFromForm(form({ kind: 'DOT_MATRIX', tagsAcross: 4, positionsPerSheet: 44 }));
    expect(dot).toEqual({
      tags_across: 4,
      positions_per_sheet: 44,
      tag_width: 27,
      printer_columns: 136,
      row_pitch_lines: 6,
      top_margin_lines: 0,
    });
  });

  it('a thermal roll sends its width and fields', () => {
    expect(layoutFromForm(form({ kind: 'THERMAL', widthChars: 32, fields: ['code'] }))).toEqual({
      width_chars: 32,
      fields: ['code'],
      barcode: false,
    });
  });
});

describe('formProblems', () => {
  it('a valid form has no problems', () => {
    expect(formProblems(form())).toEqual([]);
  });

  it('the name is required and at most 60 characters', () => {
    expect(formProblems(form({ name: '   ' }))).toEqual([
      { field: 'name', key: 'labels.tpl.nameRequired' },
    ]);
    expect(formProblems(form({ name: 'x'.repeat(61) }))).toEqual([
      { field: 'name', key: 'labels.tpl.nameLong' },
    ]);
  });

  it('the ranges match the backend (F14-FR-012): out of range or not a whole number is flagged at the field', () => {
    expect(formProblems(form({ kind: 'DOT_MATRIX', tagsAcross: 0 }))).toContainEqual({
      field: 'tagsAcross',
      key: 'labels.tpl.range',
    });
    expect(formProblems(form({ kind: 'DOT_MATRIX', positionsPerSheet: 1.5 }))).toContainEqual({
      field: 'positionsPerSheet',
      key: 'labels.tpl.range',
    });
    expect(formProblems(form({ kind: 'A4_SHEET', rows: 21 }))).toContainEqual({
      field: 'rows',
      key: 'labels.tpl.range',
    });
    expect(formProblems(form({ kind: 'A4_SHEET', margins: [15, 15, 101, 15] }))).toContainEqual({
      field: 'margin2',
      key: 'labels.tpl.range',
    });
    expect(formProblems(form({ kind: 'THERMAL', widthChars: 19 }))).toContainEqual({
      field: 'widthChars',
      key: 'labels.tpl.range',
    });
  });

  it('a sheet or roll needs at least one field', () => {
    expect(formProblems(form({ kind: 'A4_SHEET', fields: [] }))).toContainEqual({
      field: 'fields',
      key: 'labels.tpl.fieldsRequired',
    });
    expect(formProblems(form({ kind: 'THERMAL', fields: [] }))).toContainEqual({
      field: 'fields',
      key: 'labels.tpl.fieldsRequired',
    });
  });
});

describe('LabelsState.source', () => {
  it('builds the source the chosen kind needs, and none while the choice is incomplete', () => {
    const saved: Record<string, unknown> = {};
    const s = new LabelsState(saved);
    s.sourceKind = 'GRN';
    s.grnId = null;
    expect(s.source()).toBeNull();
    s.grnId = 7;
    expect(s.source()).toEqual({ kind: 'GRN', id: 7 });

    s.sourceKind = 'STOCK_COUNT';
    s.countId = 4;
    expect(s.source()).toEqual({ kind: 'STOCK_COUNT', id: 4 });

    s.sourceKind = 'PRICE_CHANGE';
    s.periodFrom = '2026-12-01';
    s.periodTo = '2026-12-31';
    expect(s.source()).toEqual({ kind: 'PRICE_CHANGE', from: '2026-12-01', to: '2026-12-31' });
    s.periodTo = '2026-11-30';
    expect(s.source()).toBeNull();

    s.sourceKind = 'ITEM';
    s.itemId = 5;
    s.itemQty = 0;
    expect(s.source()).toBeNull();
    s.itemQty = 3;
    expect(s.source()).toEqual({ kind: 'ITEM', id: 5, qty: 3 });
  });

  it('keeps the choices for the next time the tab opens', () => {
    const saved: Record<string, unknown> = {};
    const s = new LabelsState(saved);
    s.sourceKind = 'PRICE_CHANGE';
    s.periodFrom = '2026-12-01';
    s.periodTo = '2026-12-31';
    s.templateId = 2;
    (s as unknown as { persist: () => void }).persist();
    const again = new LabelsState(saved);
    expect(again.sourceKind).toBe('PRICE_CHANGE');
    expect(again.periodFrom).toBe('2026-12-01');
    expect(again.templateId).toBe(2);
  });
});
