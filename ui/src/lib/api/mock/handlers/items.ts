import type { Item, ItemCard, ItemsCreateRequest } from '../../types';
import { addDays } from '../../../format/date';
import { marginBpOf } from '../rules/rounding';
import { fifoValueFor, onHandAt } from '../rules/stock';
import { writeAudit } from './audit';
import { applyReferences } from './refdata';
import { fail, requirePermission, requireSession, type Ctx, type HandlerTable } from './context';

function canSeeCost(ctx: Ctx): boolean {
  return ctx.permissions.includes('items.view_cost');
}

function nextItemId(ctx: Ctx): number {
  return Math.max(0, ...ctx.db.items.map((i) => i.id)) + 1;
}

function maskCost(item: Item, cost: boolean): Item {
  const out = structuredClone(item);
  if (cost) return out;
  out.last_cost = 0;
  out.margin_bp = 0;
  out.last_supplier_discount_bp = 0;
  return out;
}

function applyWrite(
  ctx: Ctx,
  item: Item,
  req: Omit<ItemsCreateRequest, 'client_request_id' | 'category_id'>,
): void {
  item.part_no = (req.part_no ?? item.part_no).trim();
  item.description = req.description.trim();
  item.unit = (req.unit ?? item.unit).trim() || 'Nos';
  item.unit_allows_decimals = req.unit_allows_decimals ?? item.unit_allows_decimals;
  item.is_stock = req.is_stock ?? item.is_stock;
  item.bin_location = (req.bin_location ?? item.bin_location).trim();
  item.selling_price =
    req.selling_price !== undefined ? Math.max(0, req.selling_price) : item.selling_price;
  item.min_price = req.min_price !== undefined ? req.min_price : item.min_price;
  item.reorder_level =
    req.reorder_level !== undefined ? Math.max(0, req.reorder_level) : item.reorder_level;
  item.reorder_qty =
    req.reorder_qty !== undefined ? Math.max(0, req.reorder_qty) : item.reorder_qty;
  item.preferred_supplier_id =
    req.preferred_supplier_id !== undefined
      ? req.preferred_supplier_id
      : item.preferred_supplier_id;
  if (req.tax_code_id !== undefined && req.tax_code_id !== null) item.tax_code_id = req.tax_code_id;
  item.is_active = req.is_active ?? item.is_active;
  if (!item.is_stock) item.bin_location = '';
  item.margin_bp = item.last_cost > 0 ? marginBpOf(item.last_cost, item.selling_price) : 0;
  applyReferences(ctx, item, req);
}

export const itemHandlers: HandlerTable = {
  items_card(ctx, req) {
    requireSession(ctx);
    const item = ctx.db.items.find((i) => i.id === req.id);
    if (!item) fail('NOT_FOUND', 'That item no longer exists.');
    const cost = canSeeCost(ctx);
    const today = ctx.db.anchor_date;

    const last_purchases = ctx.db.grns
      .filter((g) => g.status === 'POSTED')
      .flatMap((g) =>
        g.lines
          .filter((l) => l.item_id === item.id)
          .map((l) => ({
            business_date: g.business_date,
            supplier_name: g.supplier_name,
            grn_no: g.number,
            qty: l.qty,
            unit_cost: cost ? l.unit_cost : 0,
            landed_unit_cost: cost ? l.landed_unit_cost : 0,
          })),
      )
      .sort((a, b) => b.business_date.localeCompare(a.business_date))
      .slice(0, 5);

    const last_sales = ctx.db.sales_invoices
      .filter((inv) => inv.status === 'POSTED')
      .flatMap((inv) =>
        inv.lines
          .filter((l) => l.item_id === item.id)
          .map((l) => ({
            business_date: inv.business_date,
            invoice_no: inv.number,
            qty: l.qty,
            unit_price: l.net_unit_price,
            amount: l.amount,
          })),
      )
      .sort((a, b) => b.business_date.localeCompare(a.business_date))
      .slice(0, 5);

    const since = ctx.db.stock_movements
      .filter(
        (m) =>
          m.item_id === item.id && m.type === 'SALE' && m.business_date >= addDays(today, -180),
      )
      .reduce((a, m) => a - m.qty, 0);
    const avg_monthly_sales = Math.round(since / 6);

    const price_history = ctx.db.price_history
      .filter((h) => h.item_id === item.id)
      .slice()
      .sort((a, b) => b.changed_at.localeCompare(a.changed_at))
      .map((h) => ({
        changed_at: h.changed_at,
        changed_by: h.changed_by,
        field: h.field,
        old_value: h.old_value,
        new_value: h.new_value,
        source: h.source,
      }));

    const card: ItemCard = {
      item: maskCost(item, cost),
      on_hand: onHandAt(ctx.db, item.id),
      avg_monthly_sales,
      last_purchases,
      last_sales,
      price_history,
      can_see_cost: cost,
      ...(cost ? { fifo_value: fifoValueFor(ctx.db, item.id) } : {}),
    };
    return structuredClone(card);
  },

  items_create(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const code = req.code.trim().toUpperCase();
    if (code === '') fail('VALIDATION', 'Enter the item code.', { field: 'code' });
    if (req.description.trim() === '')
      fail('VALIDATION', 'Enter the item description.', { field: 'description' });
    if (ctx.db.items.some((i) => i.code.toUpperCase() === code))
      fail('VALIDATION', 'That item code is already used.', { field: 'code' });
    if ((req.selling_price ?? 0) > 0 && !ctx.permissions.includes('items.edit_price'))
      fail('FORBIDDEN', 'Setting a selling price needs the price permission.', {
        field: 'selling_price',
      });

    const item: Item = {
      id: nextItemId(ctx),
      code,
      part_no: '',
      description: '',
      make_id: null,
      make: '',
      category_id: null,
      category: '',
      unit: 'Nos',
      unit_allows_decimals: false,
      is_stock: true,
      bin_location: '',
      selling_price: 0,
      min_price: null,
      last_cost: 0,
      margin_bp: 0,
      last_supplier_discount_bp: 0,
      reorder_level: 0,
      reorder_qty: 0,
      preferred_supplier_id: null,
      tax_code_id: req.tax_code_id ?? null,
      barcodes: [],
      fitments: [],
      equivalent_ids: [],
      is_active: true,
      row_version: 1,
    };
    applyWrite(ctx, item, req);
    ctx.db.items.push(item);
    writeAudit(ctx, 'CREATE', 'item', item.code);
    return maskCost(item, canSeeCost(ctx));
  },

  /** F04-FR-004: an internal EAN-13 (`2` + item id + check digit); asking again returns the same one. */
  items_generate_barcode(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const item = ctx.db.items.find((i) => i.id === req.id);
    if (!item) fail('NOT_FOUND', 'That item no longer exists.');
    const digits = `2${String(item.id).padStart(11, '0')}`;
    const sum = [...digits].reduce((a, d, i) => a + Number(d) * (i % 2 === 0 ? 1 : 3), 0);
    const barcode = `${digits}${(10 - (sum % 10)) % 10}`;
    if (!item.barcodes.includes(barcode)) item.barcodes.push(barcode);
    writeAudit(ctx, 'UPDATE', 'item', `${item.code}: ${barcode}`);
    return { barcode };
  },

  items_update(ctx, req) {
    requirePermission(ctx, 'items.edit');
    const item = ctx.db.items.find((i) => i.id === req.id);
    if (!item) fail('NOT_FOUND', 'That item no longer exists.');
    if (req.row_version !== undefined && req.row_version !== item.row_version)
      fail('CONFLICT', 'This item was changed by someone else. Reload and try again.');

    const code = req.code.trim().toUpperCase();
    if (code === '') fail('VALIDATION', 'Enter the item code.', { field: 'code' });
    if (ctx.db.items.some((i) => i.id !== item.id && i.code.toUpperCase() === code))
      fail('VALIDATION', 'That item code is already used.', { field: 'code' });

    const priceChanged =
      req.selling_price !== undefined && req.selling_price !== item.selling_price;
    if (priceChanged && !ctx.permissions.includes('items.edit_price'))
      fail('FORBIDDEN', 'Changing the selling price needs the price permission.', {
        field: 'selling_price',
      });

    const oldPrice = item.selling_price;
    applyWrite(ctx, item, req);
    item.code = code;
    if (priceChanged) {
      ctx.db.price_history.push({
        id: Math.max(0, ...ctx.db.price_history.map((h) => h.id)) + 1,
        item_id: item.id,
        changed_at: new Date(ctx.now()).toISOString(),
        changed_by: ctx.user?.code ?? '',
        field: 'selling_price',
        old_value: oldPrice,
        new_value: item.selling_price,
        source: 'MANUAL',
      });
    }
    item.row_version += 1;
    writeAudit(
      ctx,
      'UPDATE',
      'item',
      priceChanged
        ? `${item.code} selling price ${oldPrice} → ${item.selling_price}`
        : `${item.code} updated`,
    );
    return maskCost(item, canSeeCost(ctx));
  },

  items_suggest_code(ctx, req) {
    requirePermission(ctx, 'items.edit', 'items.edit_price');
    const type = (req.type_letter ?? 'G').toUpperCase();
    const category = (req.category ?? 'GEN').trim().toUpperCase() || 'GEN';
    const model = (req.model ?? 'NEW').trim().toUpperCase() || 'NEW';
    const base = `${type}${category} ${model} `;
    let max = 0;
    for (const i of ctx.db.items) {
      if (!i.code.startsWith(base)) continue;
      const n = Number(i.code.slice(base.length));
      if (Number.isFinite(n)) max = Math.max(max, n);
    }
    return { code: `${base}${String(max + 1).padStart(2, '0')}` };
  },
};
