import type { Cents, Milli, Ymd } from '../../types';
import type { DbState } from '../db';

export interface CostLayer {
  qty: Milli;
  unit_cost: Cents;
}

function movementsUpTo(db: DbState, itemId: number, asOf?: Ymd) {
  return db.stock_movements
    .filter((m) => m.item_id === itemId && (asOf === undefined || m.business_date <= asOf))
    .slice()
    .sort((a, b) => a.business_date.localeCompare(b.business_date) || a.id - b.id);
}

/** F05-BR-001: on-hand = Σ movement quantities. */
export function onHandAt(db: DbState, itemId: number, asOf?: Ymd): Milli {
  return movementsUpTo(db, itemId, asOf).reduce((a, m) => a + m.qty, 0);
}

/**
 * F05-FR-011/F05-FR-010: FIFO layers are derived by replaying the append-only movements.
 * An outbound that outruns the layers leaves an unfunded quantity; the next inbound settles
 * that first and only the remainder creates a new layer. Layers therefore equal the positive
 * on-hand, and valuation always agrees with the ledger.
 */
export function layersFor(db: DbState, itemId: number, asOf?: Ymd): CostLayer[] {
  const layers: CostLayer[] = [];
  let unfunded = 0;
  for (const m of movementsUpTo(db, itemId, asOf)) {
    if (m.qty > 0) {
      let incoming = m.qty;
      if (unfunded > 0) {
        const settle = Math.min(unfunded, incoming);
        unfunded -= settle;
        incoming -= settle;
      }
      if (incoming > 0) layers.push({ qty: incoming, unit_cost: m.unit_cost });
    } else {
      let need = -m.qty;
      while (need > 0 && layers.length > 0) {
        const layer = layers[0];
        if (!layer) break;
        const take = Math.min(layer.qty, need);
        layer.qty -= take;
        need -= take;
        if (layer.qty <= 0) layers.shift();
      }
      if (need > 0) unfunded += need;
    }
  }
  return layers.filter((l) => l.qty > 0);
}

export function fifoValueFor(db: DbState, itemId: number, asOf?: Ymd): Cents {
  return layersFor(db, itemId, asOf).reduce(
    (a, l) => a + Math.round((l.qty * l.unit_cost) / 1000),
    0,
  );
}
