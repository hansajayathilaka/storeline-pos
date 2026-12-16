// Pure translations for F14 labels: template rows, columns and layout, the item lines of a sheet, the
// source label, the render, the preview's request id and the print result.
// The routes (routes.ts) make the calls; these functions only read and build shapes.
import type { BackendResponse } from './backend';
import type {
  LabelCountOption,
  LabelDecodeResult,
  LabelItem,
  LabelRender,
  LabelSheetPreview,
  LabelSource,
  LabelTemplate,
  LabelsPrintResult,
} from '../contract/p1';

type BTemplate = BackendResponse<'label_templates_list'>['templates'][number];
type BJobLine = BackendResponse<'labels_job_from_grn'>['lines'][number];
type BItem = BackendResponse<'items_get'>;
type BPreview = BackendResponse<'labels_preview'>;
type BPrint = BackendResponse<'labels_print'>;
type BCount = BackendResponse<'stock_count_list'>['counts'][number];
type BDecode = BackendResponse<'labels_decode'>;

/** The backend's built-in defaults (sl-app labels.rs), used when a layout key is not set. */
const TAG_POSITIONS = 55;
const TAG_ACROSS = 5;
const A4_ROWS = 8;
const A4_COLUMNS = 3;

function layoutInt(layout: Record<string, unknown>, key: string, fallback: number): number {
  const v = layout[key];
  return typeof v === 'number' ? v : fallback;
}

function layoutFlag(layout: Record<string, unknown>, key: string): boolean {
  return layout[key] === true;
}

/**
 * A template as the screen lists it. Rows and columns are read from the layout JSON: a dot-matrix
 * tag sheet is `tags_across` wide, a thermal roll is one column, an A4 sheet is `rows` by `columns`.
 * Barcodes are a thermal or A4 option; dot-matrix tags are text only (F14-BR-003).
 */
export function labelTemplateFromBackend(t: BTemplate): LabelTemplate {
  const layout = t.layout as Record<string, unknown>;
  let rows = 1;
  let columns = 1;
  if (t.kind === 'DOT_MATRIX') {
    columns = layoutInt(layout, 'tags_across', TAG_ACROSS);
    rows = Math.ceil(layoutInt(layout, 'positions_per_sheet', TAG_POSITIONS) / columns);
  } else if (t.kind === 'A4_SHEET') {
    rows = layoutInt(layout, 'rows', A4_ROWS);
    columns = layoutInt(layout, 'columns', A4_COLUMNS);
  }
  return {
    id: t.id,
    name: t.name,
    kind: t.kind,
    rows,
    columns,
    barcode: t.kind !== 'DOT_MATRIX' && layoutFlag(layout, 'barcode'),
    is_default: t.is_default,
    layout,
    version: t.version,
  };
}

/** The template a request means: the one it names, else the default, else the first. */
export function pickTemplate(
  templates: BTemplate[],
  id: number | undefined,
): BTemplate | undefined {
  if (id !== undefined) return templates.find((t) => t.id === id);
  return templates.find((t) => t.is_default) ?? templates[0];
}

/** A job line as a sheet line. Description and price come from the item; the backend gives no price or barcode code. */
export function labelItemFromBackend(line: BJobLine, item: BItem): LabelItem {
  return {
    item_id: line.item_id,
    code: line.item_code,
    description: item.description,
    price: item.selling_price,
    // Null without items.view_cost, as the backend has it: the sheet shows no cost then.
    cost: item.last_cost ?? null,
    qty: line.qty,
  };
}

/** The rendered sheet: text for dot-matrix and thermal, SVG for A4. */
export function renderFromBackend(p: BPreview): LabelRender {
  return { format: p.format, content: p.content, pages: p.pages };
}

/** The sheet the screen shows, from the template, the source, its label, the job's lines and the render. */
export function labelSheetFromBackend(input: {
  template: LabelTemplate;
  source: LabelSource;
  sourceLabel: string;
  labels: LabelItem[];
  render: BPreview;
}): LabelSheetPreview {
  return {
    template: input.template,
    source: input.source,
    source_label: input.sourceLabel,
    start_position: input.render.start_position,
    columns: input.template.columns,
    labels: input.labels,
    render: renderFromBackend(input.render),
  };
}

/** The label of a stock count for the sheet and the picker: its number, else a placeholder until posted. */
export function countLabel(count: { id: number; number: string | null }): string {
  return count.number ?? `Count ${count.id}`;
}

/** A posted count as a picker option. */
export function countOptionFromBackend(c: BCount): LabelCountOption {
  return { id: c.id, number: countLabel(c), business_date: c.business_date };
}

/** The source as a key for the preview's request id: one key per source and template. */
function sourceKey(source: LabelSource): string {
  switch (source.kind) {
    case 'GRN':
      return `grn-${source.id}`;
    case 'STOCK_COUNT':
      return `count-${source.id}`;
    case 'PRICE_CHANGE':
      return `prices-${source.from}-${source.to}`;
    case 'ITEM':
      return `item-${source.id}-${source.qty}`;
  }
}

/**
 * A preview key for the job a preview reads. The backend replays a request id with the stored result,
 * so one key per user, source and template keeps a preview from making a new job on every refresh.
 */
export function previewRequestId(userId: number, source: LabelSource, templateId: number): string {
  return `label-preview-${userId}-${sourceKey(source)}-${templateId}`;
}

/** The print result: the job, the labels printed, and when (the backend job's print time). */
export function labelsPrintFromBackend(res: BPrint, now: string): LabelsPrintResult {
  return {
    job_id: res.job.id,
    printed_labels: res.printed_labels,
    printed_at: res.job.printed_at ?? now,
  };
}

/** A decoded price: the amount in cents and its text (`Rs 605.00`). */
export function decodeFromBackend(res: BDecode): LabelDecodeResult {
  return { amount: res.amount, text: res.text };
}

/** The source label of a price-change sheet: the period it covers. */
export function periodLabel(from: string, to: string): string {
  return `Prices changed ${from} to ${to}`;
}
