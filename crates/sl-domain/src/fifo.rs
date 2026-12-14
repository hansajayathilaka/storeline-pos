use crate::date::DateYmd;
use crate::money::{Money, div_round_half_away};
use crate::qty::Qty;
use rust_decimal::prelude::*;

/// A FIFO cost layer: an inbound quantity at a unit cost, partially consumable.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layer {
    pub id: i64,
    pub date: DateYmd,
    pub unit_cost: Money,
    pub qty_remaining: Qty,
}

/// One outbound consumption of a layer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Consumption {
    pub layer_id: i64,
    pub qty: Qty,
    pub unit_cost: Money,
}

/// Result of allocating an outbound quantity across layers (F05-FR-011).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Allocation {
    pub consumptions: Vec<Consumption>,
    /// Quantity that could not be covered by any layer (negative stock).
    pub unfunded_qty: Qty,
    /// Total cost in cents × 10⁴ (four extra decimals, data-conventions §2).
    pub cost_e4: i64,
}

impl Allocation {
    /// Total cost rounded to cents.
    pub fn cost_cents(&self) -> Money {
        Money::from_cents(div_round_half_away(self.cost_e4 as i128, 10_000) as i64)
    }

    pub fn consumed_qty(&self) -> Qty {
        Qty(self.consumptions.iter().map(|c| c.qty.0).sum())
    }
}

/// Allocate `qty` outbound across `layers`, oldest first (F05-BR-003). Mutates the
/// layers' `qty_remaining`. Any uncovered remainder is costed at `last_cost` and
/// reported as unfunded (F05-FR-003 negative stock).
pub fn allocate(layers: &mut [Layer], qty: Qty, last_cost: Money) -> Allocation {
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|&a, &b| {
        layers[a]
            .date
            .cmp(&layers[b].date)
            .then(layers[a].id.cmp(&layers[b].id))
    });

    let mut remaining = qty.0;
    let mut consumptions = Vec::new();
    let mut total_cost = Decimal::ZERO;

    for &i in &order {
        if remaining <= 0 {
            break;
        }
        let avail = layers[i].qty_remaining.0;
        if avail <= 0 {
            continue;
        }
        let take = remaining.min(avail);
        let cost = Decimal::from(layers[i].unit_cost.0) * Decimal::from(take) / Decimal::from(1000);
        total_cost += cost;
        consumptions.push(Consumption {
            layer_id: layers[i].id,
            qty: Qty(take),
            unit_cost: layers[i].unit_cost,
        });
        layers[i].qty_remaining = Qty(avail - take);
        remaining -= take;
    }

    let unfunded_qty = Qty(remaining);
    if remaining > 0 {
        total_cost += Decimal::from(last_cost.0) * Decimal::from(remaining) / Decimal::from(1000);
    }

    let cost_e4 = (total_cost * Decimal::from(10_000)).round();
    let cost_e4 = cost_e4
        .to_i64()
        .unwrap_or_else(|| unreachable!("FIFO cost exceeds i64"));

    Allocation {
        consumptions,
        unfunded_qty,
        cost_e4,
    }
}

/// A provisional (unfunded) issue waiting for an inbound to settle it.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unfunded {
    pub qty: Qty,
    pub provisional_cost: Money,
}

/// An inbound quantity at a unit cost (a new layer).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Inbound {
    pub qty: Qty,
    pub unit_cost: Money,
}

/// Result of settling unfunded issues with an inbound (F05-FR-010/012).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Settlement {
    pub settled_qty: Qty,
    /// Cost difference posted to cost of sales: `(actual − provisional) × qty`.
    pub correction: Money,
    pub remaining_inbound: Qty,
}

/// Settle unfunded issues oldest-first against an inbound; the cost difference is
/// posted as a correction (F05-AC-002). Uses `rust_decimal` for the intermediate.
pub fn settle_unfunded(unfunded: &Unfunded, inbound: &Inbound) -> Settlement {
    let settled = unfunded.qty.0.min(inbound.qty.0);
    let diff_cents = inbound.unit_cost.0 - unfunded.provisional_cost.0;
    let correction = Decimal::from(diff_cents) * Decimal::from(settled) / Decimal::from(1000);
    let correction = correction.round();
    let correction = Money::from_cents(
        correction
            .to_i64()
            .unwrap_or_else(|| unreachable!("correction exceeds i64")),
    );

    Settlement {
        settled_qty: Qty(settled),
        correction,
        remaining_inbound: Qty(inbound.qty.0 - settled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    fn layer(id: i64, day: i64, cost: i64, qty: i64) -> Layer {
        Layer {
            id,
            date: DateYmd::parse("2026-01-01").unwrap().add_days(day).unwrap(),
            unit_cost: Money::from_cents(cost),
            qty_remaining: Qty::from_thousandths(qty),
        }
    }

    #[test]
    fn f05_ac_001_sell_7_from_5at100_5at120_costs_740() {
        let mut layers = vec![layer(1, 0, 10000, 5000), layer(2, 1, 12000, 5000)];
        let alloc = allocate(
            &mut layers,
            Qty::from_thousandths(7000),
            Money::from_cents(12000),
        );
        assert_eq!(alloc.cost_cents(), Money::from_cents(74000));
        assert_eq!(alloc.unfunded_qty, Qty::ZERO);
        assert_eq!(alloc.consumptions.len(), 2);
        assert_eq!(alloc.consumptions[0].qty, Qty::from_thousandths(5000));
        assert_eq!(alloc.consumptions[1].qty, Qty::from_thousandths(2000));
        assert_eq!(layers[0].qty_remaining, Qty::ZERO);
        assert_eq!(layers[1].qty_remaining, Qty::from_thousandths(3000));
    }

    #[test]
    fn f05_ac_002_unfunded_then_receive_posts_10_correction() {
        // On-hand 2 @ Rs 120; sell 3 → 1 unfunded at last cost Rs 120.
        let mut layers = vec![layer(1, 0, 12000, 2000)];
        let alloc = allocate(
            &mut layers,
            Qty::from_thousandths(3000),
            Money::from_cents(12000),
        );
        assert_eq!(alloc.unfunded_qty, Qty::from_thousandths(1000));

        let unfunded = Unfunded {
            qty: Qty::from_thousandths(1000),
            provisional_cost: Money::from_cents(12000),
        };
        let inbound = Inbound {
            qty: Qty::from_thousandths(10000),
            unit_cost: Money::from_cents(13000),
        };
        let settlement = settle_unfunded(&unfunded, &inbound);
        assert_eq!(settlement.settled_qty, Qty::from_thousandths(1000));
        assert_eq!(settlement.correction, Money::from_cents(1000));
        assert_eq!(settlement.remaining_inbound, Qty::from_thousandths(9000));
    }

    #[test]
    fn f05_br_003_fifo_consumes_oldest_layer_first() {
        // Newer layer (day 5, id 2) listed first; oldest must still be consumed first.
        let mut layers = vec![layer(2, 5, 12000, 5000), layer(1, 0, 10000, 5000)];
        let alloc = allocate(
            &mut layers,
            Qty::from_thousandths(3000),
            Money::from_cents(12000),
        );
        assert_eq!(alloc.consumptions[0].layer_id, 1);
        assert_eq!(alloc.consumptions[0].qty, Qty::from_thousandths(3000));
        assert_eq!(alloc.cost_cents(), Money::from_cents(30000));
    }

    proptest! {
        #[test]
        fn f05_br_001_prop_qty_conserved(
            layer_count in 1usize..20usize,
            qty in 0i64..1_000_000i64,
        ) {
            let mut layers: Vec<Layer> = (0..layer_count as i64)
                .map(|i| layer(i + 1, i, 10_000 + (i * 100), 50_000))
                .collect();
            let total_before: i64 = layers.iter().map(|l| l.qty_remaining.0).sum();
            let request = qty.min(total_before);
            let alloc = allocate(&mut layers, Qty::from_thousandths(request), Money::from_cents(12_000));
            let consumed = alloc.consumed_qty().0;
            let remaining: i64 = layers.iter().map(|l| l.qty_remaining.0).sum();
            prop_assert_eq!(consumed + alloc.unfunded_qty.0, request);
            prop_assert_eq!(total_before, consumed + remaining);
        }

        #[test]
        fn f05_fr_011_prop_value_conserved(
            layer_count in 1usize..20usize,
            qty in 0i64..1_000_000i64,
        ) {
            let mut layers: Vec<Layer> = (0..layer_count as i64)
                .map(|i| layer(i + 1, i, 10_000 + (i * 100), 50_000))
                .collect();
            let total_before: i64 = layers.iter().map(|l| l.qty_remaining.0).sum();
            let request = qty.min(total_before);
            let last_cost = Money::from_cents(12_000);
            let alloc = allocate(&mut layers, Qty::from_thousandths(request), last_cost);

            // Cost equals the weighted sum of consumed qty × unit cost, rounded to cents.
            let expected_e4: i128 = alloc.consumptions.iter()
                .map(|c| c.qty.0 as i128 * c.unit_cost.0 as i128 * 10)
                .sum::<i128>()
                + alloc.unfunded_qty.0 as i128 * last_cost.0 as i128 * 10;
            let expected = div_round_half_away(expected_e4, 10_000) as i64;
            prop_assert_eq!(alloc.cost_cents().cents(), expected);
        }
    }
}
