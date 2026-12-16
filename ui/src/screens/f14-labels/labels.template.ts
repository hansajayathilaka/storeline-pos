// The template editor's form, as pure functions: the form from a template, the layout the backend is
// sent for each kind (F14 §6 keys only), and the checks the form makes before it saves. The backend
// checks the layout again (F14-FR-012); these checks only give the user a message at the field.
import type { LabelTemplate, LabelTemplateKind } from '../../lib/api/types';

/** The label fields a sheet or roll can show (F14-FR-002); `barcode` also turns on the barcode. */
export const LABEL_FIELDS = ['code', 'description', 'selling_price', 'barcode'] as const;
export type LabelField = (typeof LABEL_FIELDS)[number];

export interface TemplateForm {
  name: string;
  kind: LabelTemplateKind;
  is_default: boolean;
  /** Dot-matrix tag sheet. */
  tagsAcross: number;
  positionsPerSheet: number;
  tagWidth: number;
  printerColumns: number;
  rowPitchLines: number;
  topMarginLines: number;
  /** A4 sheet. */
  rows: number;
  columns: number;
  labelWidthMm: number;
  labelHeightMm: number;
  /** Top, right, bottom, left. */
  margins: [number, number, number, number];
  /** Thermal roll. */
  widthChars: number;
  /** A4 and thermal: the fields a label shows. */
  fields: LabelField[];
}

/** The built-in renderer defaults (sl-app labels.rs), used when a template does not set a key. */
const DEFAULTS = {
  tagsAcross: 5,
  positionsPerSheet: 55,
  tagWidth: 27,
  printerColumns: 136,
  rowPitchLines: 6,
  topMarginLines: 0,
  rows: 8,
  columns: 3,
  labelWidthMm: 60,
  labelHeightMm: 35,
  margins: [15, 15, 15, 15] as [number, number, number, number],
  widthChars: 42,
  fields: ['code', 'description', 'selling_price', 'barcode'] as LabelField[],
};

function num(layout: Record<string, unknown>, key: string, fallback: number): number {
  const v = layout[key];
  return typeof v === 'number' ? v : fallback;
}

/** The editor's form for a template, or a blank form of `kind` for a new template. */
export function formFromTemplate(
  template: LabelTemplate | null,
  kind: LabelTemplateKind = 'DOT_MATRIX',
): TemplateForm {
  const layout = template?.layout ?? {};
  const fields = Array.isArray(layout.fields)
    ? (layout.fields.filter((f): f is LabelField =>
        (LABEL_FIELDS as readonly string[]).includes(String(f)),
      ) as LabelField[])
    : DEFAULTS.fields;
  const margins =
    Array.isArray(layout.margins_mm) && layout.margins_mm.length === 4
      ? (layout.margins_mm.map((m) => Number(m)) as [number, number, number, number])
      : DEFAULTS.margins;
  return {
    name: template?.name ?? '',
    kind: template?.kind ?? kind,
    is_default: template?.is_default ?? false,
    tagsAcross: num(layout, 'tags_across', DEFAULTS.tagsAcross),
    positionsPerSheet: num(layout, 'positions_per_sheet', DEFAULTS.positionsPerSheet),
    tagWidth: num(layout, 'tag_width', DEFAULTS.tagWidth),
    printerColumns: num(layout, 'printer_columns', DEFAULTS.printerColumns),
    rowPitchLines: num(layout, 'row_pitch_lines', DEFAULTS.rowPitchLines),
    topMarginLines: num(layout, 'top_margin_lines', DEFAULTS.topMarginLines),
    rows: num(layout, 'rows', DEFAULTS.rows),
    columns: num(layout, 'columns', DEFAULTS.columns),
    labelWidthMm: num(layout, 'label_width_mm', DEFAULTS.labelWidthMm),
    labelHeightMm: num(layout, 'label_height_mm', DEFAULTS.labelHeightMm),
    margins,
    widthChars: num(layout, 'width_chars', DEFAULTS.widthChars),
    fields,
  };
}

/**
 * The layout the backend is sent for the form's kind: exactly the keys that kind reads. A barcode is
 * drawn only when the barcode field is chosen (the renderer needs both), so one control sets both.
 */
export function layoutFromForm(form: TemplateForm): Record<string, unknown> {
  switch (form.kind) {
    case 'DOT_MATRIX':
      return {
        tags_across: form.tagsAcross,
        positions_per_sheet: form.positionsPerSheet,
        tag_width: form.tagWidth,
        printer_columns: form.printerColumns,
        row_pitch_lines: form.rowPitchLines,
        top_margin_lines: form.topMarginLines,
      };
    case 'A4_SHEET':
      return {
        rows: form.rows,
        columns: form.columns,
        label_width_mm: form.labelWidthMm,
        label_height_mm: form.labelHeightMm,
        margins_mm: [...form.margins],
        fields: [...form.fields],
        barcode: form.fields.includes('barcode'),
      };
    case 'THERMAL':
      return {
        width_chars: form.widthChars,
        fields: [...form.fields],
        barcode: form.fields.includes('barcode'),
      };
  }
}

/** A field the form has a problem with: the field name and a message key (i18n). */
export interface FormProblem {
  field: string;
  key: string;
}

function range(
  problems: FormProblem[],
  field: string,
  value: number,
  min: number,
  max: number,
): void {
  if (!Number.isFinite(value) || !Number.isInteger(value) || value < min || value > max) {
    problems.push({ field, key: 'labels.tpl.range' });
  }
}

/** The checks the editor makes before it saves (the backend checks the same ranges). */
export function formProblems(form: TemplateForm): FormProblem[] {
  const problems: FormProblem[] = [];
  const name = form.name.trim();
  if (name === '') problems.push({ field: 'name', key: 'labels.tpl.nameRequired' });
  if (name.length > 60) problems.push({ field: 'name', key: 'labels.tpl.nameLong' });
  switch (form.kind) {
    case 'DOT_MATRIX':
      range(problems, 'tagsAcross', form.tagsAcross, 1, 20);
      range(problems, 'positionsPerSheet', form.positionsPerSheet, 1, 500);
      range(problems, 'tagWidth', form.tagWidth, 1, 80);
      range(problems, 'printerColumns', form.printerColumns, 40, 200);
      range(problems, 'rowPitchLines', form.rowPitchLines, 1, 20);
      range(problems, 'topMarginLines', form.topMarginLines, 0, 20);
      break;
    case 'A4_SHEET':
      range(problems, 'rows', form.rows, 1, 20);
      range(problems, 'columns', form.columns, 1, 10);
      range(problems, 'labelWidthMm', form.labelWidthMm, 1, 210);
      range(problems, 'labelHeightMm', form.labelHeightMm, 1, 297);
      form.margins.forEach((m, i) => {
        if (!Number.isFinite(m) || m < 0 || m > 100) {
          problems.push({ field: `margin${i}`, key: 'labels.tpl.range' });
        }
      });
      if (form.fields.length === 0)
        problems.push({ field: 'fields', key: 'labels.tpl.fieldsRequired' });
      break;
    case 'THERMAL':
      range(problems, 'widthChars', form.widthChars, 20, 80);
      if (form.fields.length === 0)
        problems.push({ field: 'fields', key: 'labels.tpl.fieldsRequired' });
      break;
  }
  return problems;
}

/** Whether a kind is a sheet that has positions (a roll has none). */
export function kindHasPositions(kind: LabelTemplateKind): boolean {
  return kind !== 'THERMAL';
}
