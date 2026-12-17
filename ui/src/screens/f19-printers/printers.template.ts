// The document template editor's form (F19-FR-007), as pure functions: the form from a template, the
// options a save sends, and the checks the form makes before it saves. The backend checks the options
// again (`validate_source`); these checks only put a message at the field.
import type {
  DocumentTemplate,
  DocumentTemplateSource,
  TemplateShowFlag,
} from '../../lib/api/contract/p1';

export type TemplateKind = DocumentTemplate['printer_kind'];

/** The flags a template can show or hide, in the order the editor lists them. */
export const SHOW_FLAGS: readonly TemplateShowFlag[] = [
  'customer_address',
  'cashier',
  'make',
  'signature_lines',
  'page_numbers',
];

/** The document types a template can be made for on the screen (the backend's `DocType` names). */
export const TEMPLATE_DOC_TYPES = [
  'SALES_INVOICE',
  'SALES_RETURN',
  'GRN',
  'PURCHASE_RETURN',
  'RECEIPT',
  'SUPPLIER_PAYMENT',
  'BANK_DEPOSIT',
] as const;

/** Columns a template may use on each printer kind (the backend's `allowed_columns`). */
export const COLUMN_CHOICES: Record<TemplateKind, readonly number[]> = {
  DOT_MATRIX: [80, 100, 136],
  THERMAL: [42, 48],
  A4: [80, 90, 100, 110, 120],
  A5: [60, 70, 80, 90],
  PDF: [80, 90, 100, 110, 120],
};

export const MAX_FOOTER = 200;
export const LINES_RANGE: readonly [number, number] = [10, 80];
export const NAME_MAX = 60;

export interface TemplateForm {
  name: string;
  doc_type: string;
  printer_kind: TemplateKind;
  is_default: boolean;
  /** The chosen columns; `null` keeps the layout default. */
  columns: number | null;
  /** Lines per page for a paged layout; `null` keeps the default. */
  lines_per_page: number | null;
  footer: string;
  show: Record<TemplateShowFlag, boolean>;
}

/** A row the editor shows as an error: an i18n key and the field it belongs to. */
export interface FormProblem {
  key: string;
  field: 'name' | 'columns' | 'lines_per_page' | 'footer';
}

/** The flags when a template does not set them: the backend's own defaults (`show` in templates). */
const SHOW_DEFAULTS: Record<TemplateShowFlag, boolean> = {
  customer_address: true,
  cashier: true,
  make: true,
  signature_lines: false,
  page_numbers: false,
};

/** Kinds with lines per page (a text page or a paged A4/A5 document). */
export function kindHasLines(kind: TemplateKind): boolean {
  return kind !== 'THERMAL';
}

/** The form for a template, or for a new one of the given document type and kind. */
export function formFromTemplate(
  tpl: DocumentTemplate | null,
  docType: string,
  kind: TemplateKind,
): TemplateForm {
  const source: DocumentTemplateSource = tpl?.source ?? {};
  const show = { ...SHOW_DEFAULTS };
  for (const flag of SHOW_FLAGS) {
    const v = source.show?.[flag];
    if (typeof v === 'boolean') show[flag] = v;
  }
  return {
    name: tpl?.name ?? '',
    doc_type: tpl?.doc_type ?? docType,
    printer_kind: tpl?.printer_kind ?? kind,
    is_default: tpl?.is_default ?? false,
    columns: source.columns ?? null,
    lines_per_page: source.lines_per_page ?? null,
    footer: source.footer ?? '',
    show,
  };
}

/** Whether text holds a control character (a line break or a tab), which a footer may not. */
function hasControl(text: string): boolean {
  return [...text].some((c) => c.charCodeAt(0) < 0x20);
}

/** The checks the form makes; an empty list means the form may be saved. */
export function formProblems(form: TemplateForm): FormProblem[] {
  const out: FormProblem[] = [];
  const name = form.name.trim();
  if (name === '') out.push({ key: 'printers.tpl.nameRequired', field: 'name' });
  else if (name.length > NAME_MAX) out.push({ key: 'printers.tpl.nameLong', field: 'name' });
  if (form.columns !== null && !COLUMN_CHOICES[form.printer_kind].includes(form.columns)) {
    out.push({ key: 'printers.tpl.columnsRange', field: 'columns' });
  }
  if (
    form.lines_per_page !== null &&
    (!Number.isInteger(form.lines_per_page) ||
      form.lines_per_page < LINES_RANGE[0] ||
      form.lines_per_page > LINES_RANGE[1])
  ) {
    out.push({ key: 'printers.tpl.linesRange', field: 'lines_per_page' });
  }
  if (form.footer.length > MAX_FOOTER || hasControl(form.footer)) {
    out.push({ key: 'printers.tpl.footerRange', field: 'footer' });
  }
  return out;
}

/** The options a save sends: only the keys the editor sets (the backend rejects unknown keys). */
export function sourceFromForm(form: TemplateForm): DocumentTemplateSource {
  const source: DocumentTemplateSource = {};
  if (form.columns !== null) source.columns = form.columns;
  if (form.lines_per_page !== null && kindHasLines(form.printer_kind)) {
    source.lines_per_page = form.lines_per_page;
  }
  const footer = form.footer.trim();
  if (footer !== '') source.footer = footer;
  source.show = Object.fromEntries(SHOW_FLAGS.map((f) => [f, form.show[f]])) as Partial<
    Record<TemplateShowFlag, boolean>
  >;
  return source;
}
