import type { LabelItem, LabelSheetPreview, LabelTemplate, LabelsPrintResult } from '../../types';
import { retailRound } from '../rules/rounding';
import { writeAudit } from './audit';
import type { DbState } from '../db';
import { fail, requirePermission, type Ctx, type HandlerTable } from './context';

const PERMISSION = 'labels.print';

/** The prototype's templates. Saved edits change these in memory (F19-FR-007). */
const TEMPLATES: LabelTemplate[] = [
  {
    id: 1,
    name: 'Dot-matrix tag sheet (5 across)',
    kind: 'DOT_MATRIX',
    rows: 4,
    columns: 5,
    barcode: false,
    is_default: true,
    layout: { tags_across: 5, positions_per_sheet: 55, lines_per_tag: 4 },
    version: 1,
  },
  {
    id: 2,
    name: 'A4 label sheet (3 × 8)',
    kind: 'A4_SHEET',
    rows: 8,
    columns: 3,
    barcode: true,
    is_default: false,
    layout: { rows: 8, columns: 3, barcode: true },
    version: 1,
  },
  {
    id: 3,
    name: 'Thermal 80 mm',
    kind: 'THERMAL',
    rows: 1,
    columns: 1,
    barcode: true,
    is_default: false,
    layout: { width_chars: 42, barcode: true },
    version: 1,
  },
];

let jobSeq = 20;

function priceCodeKey(ctx: Ctx): string {
  const setting = ctx.db.settings.find((s) => s.key === 'labels.price_code_key');
  const value = typeof setting?.value === 'string' ? setting.value : 'BTUSHARIDK';
  return value.length === 10 ? value : 'BTUSHARIDK';
}

/** F14-BR-001: replace each digit with its letter from the key. */
export function encodePrice(key: string, rupees: number): string {
  return String(Math.max(0, Math.trunc(rupees)))
    .split('')
    .map((d) => key[Number(d)] ?? '?')
    .join('');
}

function codedSelling(ctx: Ctx, cents: number): string {
  const rounded = retailRound(cents);
  return encodePrice(priceCodeKey(ctx), Math.floor(rounded / 100));
}

function codedCost(ctx: Ctx, cents: number): string {
  return encodePrice(priceCodeKey(ctx), Math.floor(cents / 100));
}

function barcodeFor(itemId: number, barcodes: string[]): string {
  const first = barcodes.find((b) => /^\d{8,13}$/.test(b));
  if (first) return first;
  return String(2_000_000_000_000 + itemId).slice(0, 13);
}

/** The prototype makes sheets from GRNs and single items only; other sources need the backend. */
function unsupported(kind: string): never {
  fail('VALIDATION', `${kind} labels are made by the backend only.`);
}

export const labelHandlers: HandlerTable = {
  label_templates_list(ctx) {
    requirePermission(ctx, PERMISSION);
    return structuredClone(TEMPLATES);
  },

  labels_sheet_preview(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const source = req.source;
    const template =
      TEMPLATES.find((t) => t.id === req.template_id) ??
      TEMPLATES.find((t) => t.is_default) ??
      TEMPLATES[0]!;
    const seeCost = ctx.permissions.includes('items.view_cost');
    const labels: LabelItem[] = [];
    let sourceLabel = '';
    if (source.kind === 'GRN') {
      const grn = ctx.db.grns.find((g) => g.id === source.id);
      if (!grn) fail('NOT_FOUND', 'That GRN no longer exists.');
      if (grn.status !== 'POSTED') fail('VALIDATION', 'Only a posted GRN can be labelled.');
      sourceLabel = `${grn.number} · ${grn.supplier_name}`;
      for (const line of grn.lines) {
        const item = ctx.db.items.find((i) => i.id === line.item_id);
        if (!item) continue;
        const count = Math.max(1, Math.round(line.label_qty / 1000));
        labels.push(...mockLabelLines(ctx, item, count, seeCost, line.landed_unit_cost));
      }
    } else if (source.kind === 'ITEM') {
      const item = ctx.db.items.find((i) => i.id === source.id);
      if (!item) fail('NOT_FOUND', 'That item no longer exists.');
      sourceLabel = item.code;
      labels.push(
        ...mockLabelLines(ctx, item, Math.max(1, source.qty), seeCost, item.last_cost ?? 0),
      );
    } else {
      unsupported(source.kind);
    }
    if (labels.length === 0) fail('VALIDATION', 'Nothing to label.');
    const preview: LabelSheetPreview = {
      template,
      source,
      source_label: sourceLabel,
      start_position: Math.max(0, req.start_position ?? 0),
      columns: template.columns,
      labels,
    };
    return structuredClone(preview);
  },

  labels_sheet_print(ctx, req) {
    requirePermission(ctx, PERMISSION);
    const source = req.source;
    let count = 0;
    if (source.kind === 'GRN') {
      const grn = ctx.db.grns.find((g) => g.id === source.id);
      if (!grn) fail('NOT_FOUND', 'That GRN no longer exists.');
      count = grn.lines.reduce((a, l) => a + Math.max(1, Math.round(l.label_qty / 1000)), 0);
    } else if (source.kind === 'ITEM') {
      count = Math.max(1, source.qty);
    } else {
      unsupported(source.kind);
    }
    jobSeq += 1;
    writeAudit(ctx, 'PRINT', 'labels', `${count} labels`);
    const result: LabelsPrintResult = {
      job_id: jobSeq,
      printed_labels: count,
      printed_at: new Date(ctx.now()).toISOString(),
    };
    return result;
  },

  // The prototype has no stock counts to label; the picker is empty.
  label_counts_posted(ctx) {
    requirePermission(ctx, PERMISSION);
    return [];
  },
};

function mockLabelLines(
  ctx: Ctx,
  item: DbState['items'][number],
  count: number,
  seeCost: boolean,
  unitCost: number,
): LabelItem[] {
  const out: LabelItem[] = [];
  for (let n = 0; n < count; n++) {
    out.push({
      item_id: item.id,
      code: item.code,
      description: item.description,
      price: item.selling_price,
      cost: seeCost ? unitCost : null,
      barcode: barcodeFor(item.id, item.barcodes),
      price_code: codedSelling(ctx, item.selling_price),
      cost_code: seeCost ? codedCost(ctx, unitCost) : null,
      qty: n + 1,
    });
  }
  return out;
}
