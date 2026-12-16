// Pure translations for F05 stock counts (normal and opening) and stock adjustments. The backend
// keeps a count's lines in the detail and its header in the post result; the screen keeps one whole
// count. Category and make names are resolved to ids by the route (routes.ts), not here. Cost fields
// are null when the user may not see cost (SEC-009); a missing note reads as an empty string.
import type { BackendRequest, BackendResponse } from './backend';
import type {
  AdjustmentLine,
  AdjustmentLineInput,
  CountLine,
  CountScopeInput,
  StockAdjustment,
  StockAdjustmentCreateRequest,
  StockAdjustmentPostRequest,
  StockAdjustmentPostResult,
  StockAdjustmentUpdateRequest,
  StockCount,
  StockCountAddLinesRequest,
  StockCountCreateRequest,
  StockCountLineInput,
  StockCountPostRequest,
  StockCountPostResult,
  StockCountVariance,
  StockCountVarianceRow,
} from '../contract/inventory';

type BDetail = BackendResponse<'stock_count_get'>;
type BCountLine = BDetail['lines'][number];
type BCount = BDetail['count'];
type BVariance = BackendResponse<'stock_count_variance'>;
type BAdjustment = BackendResponse<'stock_adjustment_get'>;
type BAdjLine = BAdjustment['lines'][number];
type BScope = BackendRequest<'stock_count_create'>['scope'];

/** A count line as the screen reads it. */
export function countLineFromBackend(l: BCountLine): CountLine {
  return {
    id: l.id,
    line_no: l.line_no,
    item_id: l.item_id,
    code: l.item_code,
    description: l.item_description,
    bin: l.bin_location ?? '',
    unit: l.unit,
    system_qty: l.system_qty,
    counted_qty: l.counted_qty,
    unit_cost: l.unit_cost,
    last_cost: l.last_cost,
    note: l.note ?? '',
    approved: l.approved,
  };
}

/** A whole count (header and lines), from `stock_count_get`, `add_lines`, `scan` or `cancel`. */
export function countFromDetail(d: BDetail): StockCount {
  return { ...countHeader(d.count), lines: d.lines.map(countLineFromBackend) };
}

/** A count header without lines (the post result, which the route completes with a read). */
export function countHeader(c: BCount): StockCount {
  return {
    id: c.id,
    number: c.number ?? null,
    mode: c.mode,
    status: c.status,
    business_date: c.business_date,
    zero_uncounted: c.zero_uncounted,
    note: c.note ?? '',
    line_count: c.line_count,
    counted_count: c.counted_count,
    posted_at: c.posted_at ?? null,
    row_version: c.row_version,
    lines: [],
  };
}

/**
 * The scope the backend takes. The route resolves the names: `categoryId` and `makeId` are an id, or
 * `undefined` when the name is blank, so the scope has no filter on it.
 */
export function scopeToBackend(
  scope: CountScopeInput,
  categoryId: number | undefined,
  makeId: number | undefined,
): BScope {
  const bin_from = scope.bin_from?.trim() ?? '';
  const bin_to = scope.bin_to?.trim() ?? '';
  return {
    ...(categoryId !== undefined ? { category_id: categoryId } : {}),
    ...(makeId !== undefined ? { make_id: makeId } : {}),
    ...(bin_from !== '' ? { bin_from } : {}),
    ...(bin_to !== '' ? { bin_to } : {}),
    item_ids: scope.item_ids ?? [],
  };
}

export function createRequestToBackend(
  req: StockCountCreateRequest,
  scope: BScope,
): BackendRequest<'stock_count_create'> {
  const note = req.note?.trim() ?? '';
  return {
    client_request_id: req.client_request_id,
    mode: req.mode,
    scope,
    ...(req.business_date !== undefined ? { business_date: req.business_date } : {}),
    ...(note !== '' ? { note } : {}),
  };
}

function countLineToBackend(
  l: StockCountLineInput,
): BackendRequest<'stock_count_add_lines'>['lines'][number] {
  const note = l.note?.trim() ?? '';
  return {
    item_id: l.item_id,
    counted_qty: l.counted_qty,
    ...(l.unit_cost !== undefined ? { unit_cost: l.unit_cost } : {}),
    ...(note !== '' ? { note } : {}),
    ...(l.approval_token ? { approval_token: l.approval_token } : {}),
  };
}

export function addLinesToBackend(
  req: StockCountAddLinesRequest,
): BackendRequest<'stock_count_add_lines'> {
  return { count_id: req.count_id, lines: req.lines.map(countLineToBackend) };
}

export function varianceFromBackend(v: BVariance): StockCountVariance {
  const rows: StockCountVarianceRow[] = v.rows.map((r) => ({
    item_id: r.item_id,
    code: r.item_code,
    description: r.item_description,
    system_qty: r.system_qty,
    counted_qty: r.counted_qty,
    difference: r.difference,
    value: r.value,
  }));
  return {
    count_id: v.count_id,
    rows,
    uncounted: v.uncounted,
    gain_value: v.gain_value,
    loss_value: v.loss_value,
  };
}

export function postRequestToBackend(
  req: StockCountPostRequest,
): BackendRequest<'stock_count_post'> {
  return {
    client_request_id: req.client_request_id,
    count_id: req.count_id,
    uncounted: req.uncounted,
    // Counts raise no warning the user must acknowledge (the backend has none for a count).
    acknowledged_warnings: [],
    business_date: req.business_date ?? null,
  };
}

/** The post result without lines; the route reads the whole count after posting. */
export function postResultFromBackend(
  res: BackendResponse<'stock_count_post'>,
): StockCountPostResult {
  return {
    count: countHeader(res.count),
    movements: res.movements,
    gain_value: res.gain_value,
    loss_value: res.loss_value,
  };
}

// ── Stock adjustments ──────────────────────────────────────────────────────────

export function adjustmentLineFromBackend(l: BAdjLine): AdjustmentLine {
  return {
    id: l.id,
    line_no: l.line_no,
    item_id: l.item_id,
    code: l.item_code,
    description: l.item_description,
    unit: l.unit,
    qty: l.qty,
    unit_cost: l.unit_cost,
    last_cost: l.last_cost,
    note: l.note ?? '',
    stock_movement_id: l.stock_movement_id,
  };
}

export function adjustmentFromBackend(a: BAdjustment): StockAdjustment {
  return {
    id: a.id,
    number: a.number ?? null,
    reason: a.reason,
    status: a.status,
    business_date: a.business_date,
    note: a.note ?? '',
    lines: a.lines.map(adjustmentLineFromBackend),
    posted_at: a.posted_at ?? null,
    row_version: a.row_version,
  };
}

function adjustmentLineToBackend(
  l: AdjustmentLineInput,
): BackendRequest<'stock_adjustment_create'>['lines'][number] {
  const note = l.note?.trim() ?? '';
  return {
    item_id: l.item_id,
    qty: l.qty,
    ...(l.unit_cost !== undefined ? { unit_cost: l.unit_cost } : {}),
    ...(note !== '' ? { note } : {}),
  };
}

export function adjustmentCreateToBackend(
  req: StockAdjustmentCreateRequest,
): BackendRequest<'stock_adjustment_create'> {
  const note = req.note?.trim() ?? '';
  return {
    client_request_id: req.client_request_id,
    reason: req.reason,
    ...(req.business_date !== undefined ? { business_date: req.business_date } : {}),
    ...(note !== '' ? { note } : {}),
    lines: req.lines.map(adjustmentLineToBackend),
  };
}

export function adjustmentUpdateToBackend(
  req: StockAdjustmentUpdateRequest,
): BackendRequest<'stock_adjustment_update'> {
  const note = req.note?.trim() ?? '';
  return {
    adjustment_id: req.adjustment_id,
    ...(req.row_version !== undefined ? { row_version: req.row_version } : {}),
    reason: req.reason,
    ...(note !== '' ? { note } : {}),
    lines: req.lines.map(adjustmentLineToBackend),
  };
}

export function adjustmentPostToBackend(
  req: StockAdjustmentPostRequest,
): BackendRequest<'stock_adjustment_post'> {
  return {
    client_request_id: req.client_request_id,
    adjustment_id: req.adjustment_id,
    acknowledged_warnings: req.acknowledged_warnings,
    ...(req.approval_token ? { approval_token: req.approval_token } : {}),
  };
}

export function adjustmentPostFromBackend(
  res: BackendResponse<'stock_adjustment_post'>,
): StockAdjustmentPostResult {
  return {
    adjustment: adjustmentFromBackend(res.adjustment),
    movements: res.movements,
    gain_value: res.gain_value,
    loss_value: res.loss_value,
    warnings: res.warnings,
  };
}
