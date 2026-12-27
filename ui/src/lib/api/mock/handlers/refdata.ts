// F03 reference lists in the mock: the same commands and refusals as the backend.
import type {
  FitmentInput,
  Item,
  ItemsUpdateRequest,
  RefData,
  RefFields,
  RefListEntry,
  RefListKind,
  RefUsage,
} from '../../types';
import { writeAudit } from './audit';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

const UPPER: RefListKind[] = ['CATEGORY', 'MAKE', 'VEHICLE_MODEL'];

const nameKey = (s: string): string => s.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '');

function ofKind(ctx: Ctx, kind: RefListKind): RefListEntry[] {
  return ctx.db.ref_entries.filter((e) => e.kind === kind);
}

function find(ctx: Ctx, kind: RefListKind, id: number, code?: string): RefListEntry {
  const entry = ofKind(ctx, kind).find((e) => (kind === 'UNIT' ? e.code === code : e.id === id));
  if (!entry) fail('NOT_FOUND', 'That entry no longer exists.');
  return entry;
}

/** The entry an item newly takes must exist and, unless it already holds it, be active. */
function chosen(
  ctx: Ctx,
  kind: RefListKind,
  id: number,
  field: string,
  held: boolean,
): RefListEntry {
  const entry = ofKind(ctx, kind).find((e) => e.id === id);
  if (!entry) fail('VALIDATION', 'That entry does not exist.', { field, reason: 'NOT_FOUND' });
  if (!held && !entry.is_active)
    fail('VALIDATION', `"${entry.name}" is deactivated.`, { field, reason: 'INACTIVE' });
  return entry;
}

function sameVehicle(a: FitmentInput, b: FitmentInput): boolean {
  return (
    a.is_universal === b.is_universal && a.brand_id === b.brand_id && a.model_id === b.model_id
  );
}

function coveredByAll(all: Item['fitments'], f: Item['fitments'][number]): boolean {
  return (
    f.model_id !== null &&
    all.some((o) => !o.is_universal && o.model_id === null && o.brand_id === f.brand_id)
  );
}

function fitmentsFor(ctx: Ctx, item: Item, wanted: FitmentInput[]): Item['fitments'] {
  const universal = { brand_id: null, model_id: null, brand: '', model: null, is_universal: true };
  if (wanted.some((f) => f.is_universal)) return [universal];
  const all = wanted.flatMap((f) => (f.model_id === null ? [f.brand_id] : []));
  const out: Item['fitments'] = [];
  for (const f of wanted) {
    const model = f.model_id === null ? null : find(ctx, 'VEHICLE_MODEL', f.model_id);
    const brandId = model ? model.brand_id : f.brand_id;
    if (brandId === null) fail('VALIDATION', 'Choose a vehicle.', { field: 'fitments' });
    if (model && all.includes(brandId)) continue;
    const next = {
      brand_id: brandId,
      model_id: model?.id ?? null,
      brand: find(ctx, 'VEHICLE_BRAND', brandId).name,
      model: model?.name ?? null,
      is_universal: false,
    };
    if (out.some((o) => sameVehicle(o, next))) continue;
    if (!item.fitments.some((o) => sameVehicle(o, next))) {
      chosen(ctx, 'VEHICLE_BRAND', brandId, 'fitments', false);
      if (model) chosen(ctx, 'VEHICLE_MODEL', model.id, 'fitments', false);
    }
    out.push(next);
  }
  return out;
}

/** Make, category and vehicles of an item write (F04-BR-006…008, F04-BR-010). */
export function applyReferences(
  ctx: Ctx,
  item: Item,
  req: Pick<ItemsUpdateRequest, 'make_id' | 'category_id' | 'fitments'>,
): void {
  if (req.category_id !== undefined) {
    const held = req.category_id === item.category_id;
    const category = chosen(ctx, 'CATEGORY', req.category_id, 'category_id', held);
    item.category_id = category.id;
    if (!held) item.category = category.short_code ?? category.name;
  }
  if (req.make_id === null) {
    item.make_id = null;
    item.make = '';
  } else if (req.make_id !== undefined) {
    const make = chosen(ctx, 'MAKE', req.make_id, 'make_id', req.make_id === item.make_id);
    item.make_id = make.id;
    item.make = make.name;
  }
  if (req.fitments !== undefined) item.fitments = fitmentsFor(ctx, item, req.fitments);
}

function refData(ctx: Ctx): RefData {
  const active = (kind: RefListKind) =>
    ofKind(ctx, kind)
      .filter((e) => e.is_active)
      .sort((a, b) => a.name.localeCompare(b.name));
  const brands = active('VEHICLE_BRAND');
  return {
    makes: active('MAKE').map((e) => ({ id: e.id, name: e.name })),
    categories: active('CATEGORY').map((e) => ({
      id: e.id,
      code: e.short_code ?? e.name,
      name: e.name,
    })),
    vehicle_brands: brands.map((e) => ({ id: e.id, name: e.name })),
    vehicle_models: brands.flatMap((b) =>
      active('VEHICLE_MODEL')
        .filter((m) => m.brand_id === b.id)
        .map((m) => ({
          id: m.id,
          brand_id: b.id,
          brand: b.name,
          model: m.name,
          kind: m.vehicle_type === 'T' ? ('THREE_WHEELER' as const) : ('MOTORCYCLE' as const),
        })),
    ),
    banks: active('BANK').map((e) => e.name),
    units: ofKind(ctx, 'UNIT')
      .filter((e) => e.is_active)
      .map((e) => ({
        code: e.code ?? e.name,
        name: e.name,
        allows_decimals: e.allows_decimal ?? false,
      })),
  };
}

function usageOf(ctx: Ctx, entry: RefListEntry): RefUsage {
  const items = (match: (i: Item) => boolean) => ctx.db.items.filter(match).length;
  const by: Record<RefListKind, [string, number][]> = {
    CATEGORY: [
      ['items', items((i) => i.category_id === entry.id)],
      ['categories', ofKind(ctx, 'CATEGORY').filter((c) => c.parent_id === entry.id).length],
    ],
    MAKE: [['items', items((i) => i.make_id === entry.id)]],
    VEHICLE_BRAND: [
      [
        'vehicle_models',
        ofKind(ctx, 'VEHICLE_MODEL').filter((m) => m.brand_id === entry.id).length,
      ],
      ['item_fitments', items((i) => i.fitments.some((f) => f.brand_id === entry.id))],
    ],
    VEHICLE_MODEL: [
      ['item_fitments', items((i) => i.fitments.some((f) => f.model_id === entry.id))],
    ],
    COUNTRY: [],
    UNIT: [['items', items((i) => i.unit === entry.code)]],
    BANK: [],
  };
  const by_entity = by[entry.kind]
    .filter(([, count]) => count > 0)
    .map(([entity, count]) => ({ entity, count }));
  return { total: by_entity.reduce((sum, e) => sum + e.count, 0), by_entity };
}

/** Put the current names on the items that use an entry (a rename, a move or a merge). */
function renameOnItems(ctx: Ctx, entry: RefListEntry): void {
  for (const i of ctx.db.items) {
    if (entry.kind === 'MAKE' && i.make_id === entry.id) i.make = entry.name;
    if (entry.kind === 'CATEGORY' && i.category_id === entry.id)
      i.category = entry.short_code ?? entry.name;
    for (const f of i.fitments) {
      if (entry.kind === 'VEHICLE_BRAND' && f.brand_id === entry.id) f.brand = entry.name;
      if (entry.kind === 'VEHICLE_MODEL' && f.model_id === entry.id) {
        f.model = entry.name;
        f.brand_id = entry.brand_id;
        f.brand = entry.brand_name ?? '';
      }
    }
  }
}

/** The new values of an entry, checked for repeats (F03-BR-001, BR-005, BR-007). */
function checked(ctx: Ctx, kind: RefListKind, fields: RefFields, self: RefListEntry | null) {
  const trimmed = fields.name.trim().replace(/\s+/g, ' ');
  const name = UPPER.includes(kind) ? trimmed.toUpperCase() : trimmed;
  if (nameKey(name) === '') fail('VALIDATION', 'Name is required.', { field: 'name' });
  const short_code = fields.short_code?.trim().toUpperCase() || null;
  const hasCode = kind === 'UNIT' || kind === 'BANK';
  const typed = hasCode ? (fields.code?.trim() ?? '') : '';
  if (hasCode && typed === '') fail('VALIDATION', 'A code is required.', { field: 'code' });
  // A unit keeps the code it was created with.
  const code = !hasCode ? null : kind === 'UNIT' && self ? self.code : typed.toUpperCase();
  const brand =
    kind === 'VEHICLE_MODEL' ? find(ctx, 'VEHICLE_BRAND', fields.brand_id ?? 0) : undefined;
  for (const e of ofKind(ctx, kind)) {
    if (e === self || (brand && e.brand_id !== brand.id)) continue;
    const field =
      code !== null && e.code?.toUpperCase() === code.toUpperCase()
        ? 'code'
        : nameKey(e.name) === nameKey(name)
          ? 'name'
          : kind === 'CATEGORY' && short_code !== null && e.short_code === short_code
            ? 'short_code'
            : null;
    if (field) {
      const message =
        field === 'short_code'
          ? `This short code is already used by "${e.name}"`
          : `"${e.name}" already exists in this list`;
      fail('CONFLICT', message, { reason: 'DUPLICATE', field, existing: structuredClone(e) });
    }
  }
  return {
    name,
    code,
    allows_decimal: kind === 'UNIT' ? (fields.allows_decimal ?? false) : null,
    short_code,
    parent_id: fields.parent_id ?? null,
    default_margin_bp: fields.default_margin_bp ?? null,
    brand_id: brand?.id ?? null,
    brand_name: brand?.name ?? null,
    vehicle_type: fields.vehicle_type ?? null,
  };
}

function setActive(
  ctx: Ctx,
  key: { kind: RefListKind; id: number; code?: string },
  active: boolean,
): RefListEntry {
  requirePermission(ctx, 'items.edit');
  const entry = find(ctx, key.kind, key.id, key.code);
  if (entry.is_active !== active) {
    entry.is_active = active;
    entry.row_version += 1;
    writeAudit(ctx, active ? 'REACTIVATE' : 'DEACTIVATE', 'refdata', entry.name);
  }
  return structuredClone(entry);
}

export const refdataHandlers: HandlerTable = {
  refdata_list(ctx) {
    requireSession(ctx);
    return refData(ctx);
  },

  refdata_entries(ctx, req) {
    requireSession(ctx);
    return structuredClone(
      ofKind(ctx, req.kind).sort(
        (a, b) =>
          (a.brand_name ?? '').localeCompare(b.brand_name ?? '') || a.name.localeCompare(b.name),
      ),
    );
  },

  refdata_create(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const values = checked(ctx, req.kind, req.fields, null);
    const entry: RefListEntry = {
      kind: req.kind,
      id: req.kind === 'UNIT' ? 0 : Math.max(0, ...ofKind(ctx, req.kind).map((e) => e.id)) + 1,
      is_active: true,
      row_version: 1,
      ...values,
    };
    ctx.db.ref_entries.push(entry);
    writeAudit(ctx, 'CREATE', 'refdata', entry.name);
    return structuredClone(entry);
  },

  refdata_update(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const entry = find(ctx, req.kind, req.id, req.code);
    if (req.row_version !== undefined && req.row_version !== entry.row_version)
      fail('CONFLICT', 'This entry was changed by someone else. Reload and try again.');
    Object.assign(entry, checked(ctx, req.kind, req.fields, entry));
    entry.row_version += 1;
    renameOnItems(ctx, entry);
    // Moving a model may leave "all models" next to it (F04-BR-006).
    for (const i of ctx.db.items)
      i.fitments = i.fitments.filter((f) => !coveredByAll(i.fitments, f));
    writeAudit(ctx, 'UPDATE', 'refdata', entry.name);
    return structuredClone(entry);
  },

  refdata_deactivate(ctx, req) {
    return setActive(ctx, req, false);
  },

  refdata_reactivate(ctx, req) {
    return setActive(ctx, req, true);
  },

  refdata_delete(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const entry = find(ctx, req.kind, req.id, req.code);
    const usage = usageOf(ctx, entry);
    if (usage.total > 0)
      fail('CONFLICT', `"${entry.name}" is in use and cannot be deleted; deactivate it instead`, {
        reason: 'IN_USE',
        usage,
      });
    ctx.db.ref_entries.splice(ctx.db.ref_entries.indexOf(entry), 1);
    writeAudit(ctx, 'DELETE', 'refdata', entry.name);
    return null;
  },

  refdata_merge(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const source = find(ctx, req.kind, req.source_id, req.source_code);
    const target = find(ctx, req.kind, req.target_id, req.target_code);
    if (source === target) fail('VALIDATION', 'Choose two different entries.', { field: 'target' });
    if (!target.is_active)
      fail('VALIDATION', 'Merge into an active entry.', { field: 'target', reason: 'INACTIVE' });
    if (req.kind === 'VEHICLE_MODEL' && source.brand_id !== target.brand_id)
      fail('CONFLICT', 'Models can only be merged within the same brand', {
        reason: 'BRAND_MISMATCH',
      });
    const moved = usageOf(ctx, source);
    let removed = 0;
    for (const i of ctx.db.items) {
      if (req.kind === 'MAKE' && i.make_id === source.id) i.make_id = target.id;
      if (req.kind === 'CATEGORY' && i.category_id === source.id) i.category_id = target.id;
      if (req.kind === 'UNIT' && i.unit === source.code) i.unit = target.code ?? i.unit;
      for (const f of i.fitments) {
        if (req.kind === 'VEHICLE_BRAND' && f.brand_id === source.id) f.brand_id = target.id;
        if (req.kind === 'VEHICLE_MODEL' && f.model_id === source.id) f.model_id = target.id;
      }
      // "All models" of a brand replaces that brand's single models (F04-BR-006).
      const kept = i.fitments.filter(
        (f, n) =>
          i.fitments.findIndex((o) => sameVehicle(o, f)) === n && !coveredByAll(i.fitments, f),
      );
      removed += i.fitments.length - kept.length;
      i.fitments = kept;
    }
    for (const e of ctx.db.ref_entries) {
      if (req.kind === 'CATEGORY' && e.kind === 'CATEGORY' && e.parent_id === source.id)
        e.parent_id = target.id;
      if (req.kind === 'VEHICLE_BRAND' && e.brand_id === source.id) {
        e.brand_id = target.id;
        e.brand_name = target.name;
      }
    }
    renameOnItems(ctx, target);
    source.is_active = false;
    writeAudit(ctx, 'MERGE', 'refdata', `${source.name} → ${target.name}`);
    return {
      moved,
      duplicate_fitments_removed: removed,
      target: structuredClone(target),
    };
  },

  refdata_usage(ctx, req) {
    requireSession(ctx);
    return usageOf(ctx, find(ctx, req.kind, req.id, req.code));
  },
};
