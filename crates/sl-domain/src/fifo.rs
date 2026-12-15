use crate::date::DateYmd;
use crate::money::{Money, div_round_half_away, i64_saturating};
use crate::qty::Qty;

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
    /// Total cost rounded to cents, half away from zero.
    pub fn cost_cents(&self) -> Money {
        Money::from_cents(i64_saturating(div_round_half_away(
            self.cost_e4 as i128,
            10_000,
        )))
    }

    pub fn consumed_qty(&self) -> Qty {
        Qty(self.consumptions.iter().map(|c| c.qty.0).sum())
    }
}

/// Failures of an allocation. Overflow is an error, never a saturated value.
#[derive(Debug, Clone, Copy, PartialEq, Eq, thiserror::Error)]
pub enum FifoError {
    #[error("the issued cost is too large to represent")]
    Overflow,
}

/// Allocate `qty` outbound across `layers`, oldest first (F05-BR-003). The layers
/// are sorted by `(date, id)` first. Mutates the layers' `qty_remaining`. Any
/// uncovered remainder is costed at `last_cost` and reported as unfunded
/// (F05-FR-003 negative stock).
pub fn allocate(layers: &mut [Layer], qty: Qty, last_cost: Money) -> Result<Allocation, FifoError> {
    let mut order: Vec<usize> = (0..layers.len()).collect();
    order.sort_by(|&a, &b| {
        layers[a]
            .date
            .cmp(&layers[b].date)
            .then(layers[a].id.cmp(&layers[b].id))
    });
    consume(layers, &order, qty, last_cost)
}

/// Allocate `qty` outbound, consuming `layers` in the order given (F05-FR-014: a
/// caller may put a preferred receipt's layers first). Mutates the layers'
/// `qty_remaining`. The uncovered remainder is costed at `last_cost`.
pub fn allocate_in_order(
    layers: &mut [Layer],
    qty: Qty,
    last_cost: Money,
) -> Result<Allocation, FifoError> {
    let order: Vec<usize> = (0..layers.len()).collect();
    consume(layers, &order, qty, last_cost)
}

/// The shared consumption core: walks `order`, taking from each layer in turn.
///
/// Cost is accumulated exactly in `cents × 10⁴` using `i128` integer math; no
/// decimal/float intermediate is used, so no half-to-even drift can occur.
fn consume(
    layers: &mut [Layer],
    order: &[usize],
    qty: Qty,
    last_cost: Money,
) -> Result<Allocation, FifoError> {
    let mut remaining = qty.0;
    let mut consumptions = Vec::new();
    let mut cost_e4: i128 = 0;

    for &i in order {
        if remaining <= 0 {
            break;
        }
        let avail = layers[i].qty_remaining.0;
        if avail <= 0 {
            continue;
        }
        let take = remaining.min(avail);
        // cost in cents × 10⁴ = unit_cost_cents × qty_thousandths × 10.
        cost_e4 += take as i128 * layers[i].unit_cost.0 as i128 * 10;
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
        cost_e4 += remaining as i128 * last_cost.0 as i128 * 10;
    }

    let cost_e4 = i64::try_from(cost_e4).map_err(|_| FifoError::Overflow)?;
    Ok(Allocation {
        consumptions,
        unfunded_qty,
        cost_e4,
    })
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
/// posted as a correction (F05-AC-002). Correction is rounded half away from zero.
pub fn settle_unfunded(unfunded: &Unfunded, inbound: &Inbound) -> Settlement {
    let settled = unfunded.qty.0.min(inbound.qty.0);
    let diff_cents = inbound.unit_cost.0 as i128 - unfunded.provisional_cost.0 as i128;
    let correction = div_round_half_away(diff_cents * settled as i128, 1000);

    Settlement {
        settled_qty: Qty(settled),
        correction: Money::from_cents(i64_saturating(correction)),
        remaining_inbound: Qty(inbound.qty.0 - settled),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;
    use std::collections::BTreeMap;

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
        )
        .unwrap();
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
        )
        .unwrap();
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
        )
        .unwrap();
        assert_eq!(alloc.consumptions[0].layer_id, 1);
        assert_eq!(alloc.consumptions[0].qty, Qty::from_thousandths(3000));
        assert_eq!(alloc.cost_cents(), Money::from_cents(30000));
    }

    #[test]
    fn f05_dc2_cost_cents_rounds_half_away_from_zero() {
        // cost_e4 = 5000 → 0.5 cent → rounds up to 1 cent (half away from zero).
        let alloc = Allocation {
            consumptions: vec![],
            unfunded_qty: Qty::ZERO,
            cost_e4: 5000,
        };
        assert_eq!(alloc.cost_cents(), Money::from_cents(1));
        // cost_e4 = -5000 → −0.5 cent → rounds to −1 cent.
        let alloc = Allocation {
            consumptions: vec![],
            unfunded_qty: Qty::ZERO,
            cost_e4: -5000,
        };
        assert_eq!(alloc.cost_cents(), Money::from_cents(-1));
    }

    #[test]
    fn f05_dc2_settle_correction_rounds_half_away_from_zero() {
        // 0.5 cent correction rounds to 1 cent, and −0.5 rounds to −1 cent.
        let plus = settle_unfunded(
            &Unfunded {
                qty: Qty::from_thousandths(500),
                provisional_cost: Money::from_cents(10000),
            },
            &Inbound {
                qty: Qty::from_thousandths(1000),
                unit_cost: Money::from_cents(10001),
            },
        );
        assert_eq!(plus.correction, Money::from_cents(1));

        let minus = settle_unfunded(
            &Unfunded {
                qty: Qty::from_thousandths(500),
                provisional_cost: Money::from_cents(10000),
            },
            &Inbound {
                qty: Qty::from_thousandths(1000),
                unit_cost: Money::from_cents(9999),
            },
        );
        assert_eq!(minus.correction, Money::from_cents(-1));
    }

    #[test]
    fn f05_fr_014_allocate_in_order_uses_the_given_order_not_fifo() {
        // The newer layer (id 2) is listed first: a preferred receipt. It must be
        // consumed before the older layer, which FIFO would pick.
        let mut layers = vec![layer(2, 5, 12000, 5000), layer(1, 0, 10000, 5000)];
        let alloc = allocate_in_order(
            &mut layers,
            Qty::from_thousandths(3000),
            Money::from_cents(12000),
        )
        .unwrap();
        assert_eq!(alloc.consumptions[0].layer_id, 2);
        assert_eq!(alloc.cost_cents(), Money::from_cents(36000));
        assert_eq!(layers[1].qty_remaining, Qty::from_thousandths(5000));
    }

    #[test]
    fn f05_fr_011_overflowing_cost_is_an_error_not_a_saturated_value() {
        // 10^9 units at 10^9 cents each is 10^18 cents, ×10^4 = 10^22 > i64::MAX.
        let mut layers = vec![layer(1, 0, 1_000_000_000, 1_000_000_000_000)];
        let result = allocate(
            &mut layers,
            Qty::from_thousandths(1_000_000_000_000),
            Money::from_cents(0),
        );
        assert_eq!(result, Err(FifoError::Overflow));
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
            let alloc = allocate(&mut layers, Qty::from_thousandths(request), Money::from_cents(12_000)).unwrap();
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
            let alloc = allocate(&mut layers, Qty::from_thousandths(request), last_cost).unwrap();

            // Cost equals the weighted sum of consumed qty × unit cost, rounded to cents.
            let expected_e4: i128 = alloc.consumptions.iter()
                .map(|c| c.qty.0 as i128 * c.unit_cost.0 as i128 * 10)
                .sum::<i128>()
                + alloc.unfunded_qty.0 as i128 * last_cost.0 as i128 * 10;
            let expected = i64_saturating(div_round_half_away(expected_e4, 10_000));
            prop_assert_eq!(alloc.cost_cents().cents(), expected);
        }

        #[test]
        fn f05_br_003_prop_random_layers_oldest_first_and_conserved(
            raw in prop::collection::vec((0i64..500i64, 0i64..1_000_000i64, 0i64..1_000_000i64), 1..20),
            request in 0i64..3_000_000i64,
        ) {
            let date_of: BTreeMap<i64, i64> = raw.iter().enumerate()
                .map(|(i, &(day, _, _))| (i as i64 + 1, day))
                .collect();
            let mut layers: Vec<Layer> = raw.iter().enumerate().map(|(i, &(day, cost, qty))| {
                Layer {
                    id: i as i64 + 1,
                    date: DateYmd::parse("2026-01-01").unwrap().add_days(day).unwrap(),
                    unit_cost: Money::from_cents(cost),
                    qty_remaining: Qty::from_thousandths(qty),
                }
            }).collect();
            // Reverse so the input order is not the sorted order.
            layers.reverse();
            let original: Vec<i64> = layers.iter().map(|l| l.qty_remaining.0).collect();
            let total_before: i128 = original.iter().map(|&q| q as i128).sum();

            let last_cost = Money::from_cents(15_000);
            let alloc = allocate(&mut layers, Qty::from_thousandths(request), last_cost).unwrap();

            // Quantity is conserved (consumed + unfunded == request, layers + consumed == before).
            let remaining: i128 = layers.iter().map(|l| l.qty_remaining.0 as i128).sum();
            prop_assert_eq!(alloc.consumed_qty().0 as i128 + alloc.unfunded_qty.0 as i128, request as i128);
            prop_assert_eq!(total_before, alloc.consumed_qty().0 as i128 + remaining);

            // Value matches an independent weighted sum (cents × 10⁴ → cents).
            let mut expected_e4: i128 = 0;
            for c in &alloc.consumptions {
                expected_e4 += c.qty.0 as i128 * c.unit_cost.0 as i128 * 10;
            }
            expected_e4 += alloc.unfunded_qty.0 as i128 * last_cost.0 as i128 * 10;
            let expected_cents = i64_saturating(div_round_half_away(expected_e4, 10_000));
            prop_assert_eq!(alloc.cost_cents().cents(), expected_cents);

            // Consumption order is oldest-first: (date, id) non-decreasing.
            let mut prev: Option<(i64, i64)> = None;
            for c in &alloc.consumptions {
                let day = date_of[&c.layer_id];
                if let Some((pday, pid)) = prev {
                    prop_assert!((pday, pid) <= (day, c.layer_id), "consumed out of order");
                }
                prev = Some((day, c.layer_id));
            }

            // Emptying is oldest-first: a layer is emptied before a newer layer is touched.
            for c in &alloc.consumptions {
                let cday = date_of[&c.layer_id];
                for l in &layers {
                    let lday = date_of[&l.id];
                    // Any layer strictly older than a touched layer must be fully emptied.
                    if (lday, l.id) < (cday, c.layer_id) {
                        prop_assert_eq!(l.qty_remaining.0, 0, "older layer {} not emptied", l.id);
                    }
                }
            }
        }

        #[test]
        fn f05_ac_002_prop_settle_unfunded_conserves_qty_and_value(
            provisional in 0i64..1_000_000i64,
            actual in 0i64..1_000_000i64,
            unfunded_qty in 0i64..1_000_000i64,
            inbound_qty in 0i64..1_000_000i64,
        ) {
            let u = Unfunded {
                qty: Qty::from_thousandths(unfunded_qty),
                provisional_cost: Money::from_cents(provisional),
            };
            let inbound = Inbound {
                qty: Qty::from_thousandths(inbound_qty),
                unit_cost: Money::from_cents(actual),
            };
            let s = settle_unfunded(&u, &inbound);

            // Quantity conservation.
            prop_assert_eq!(s.settled_qty.0, unfunded_qty.min(inbound_qty));
            prop_assert_eq!(s.remaining_inbound.0, inbound_qty - s.settled_qty.0);

            // Value: provisional cost of settled + correction×1000 ≈ actual cost of settled
            // (cents × thousandths; the only residual is the rounding embedded in `correction`).
            let diff = actual as i128 - provisional as i128;
            let expected = i64_saturating(div_round_half_away(diff * s.settled_qty.0 as i128, 1000));
            prop_assert_eq!(s.correction.cents(), expected);

            let left = provisional as i128 * s.settled_qty.0 as i128 + s.correction.cents() as i128 * 1000;
            let right = actual as i128 * s.settled_qty.0 as i128;
            prop_assert!((left - right).abs() <= 500, "value not conserved within rounding");
        }
    }
}
