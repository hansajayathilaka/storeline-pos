use crate::money::Money;
use thiserror::Error;

/// Vehicle type letter used in the item code (F04-FR-002).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum VehicleType {
    Motorcycle,
    ThreeWheeler,
    General,
}

impl VehicleType {
    pub const fn letter(self) -> char {
        match self {
            VehicleType::Motorcycle => 'M',
            VehicleType::ThreeWheeler => 'T',
            VehicleType::General => 'G',
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum ItemPriceError {
    #[error("selling price cannot be negative")]
    NegativeSellingPrice,
    #[error("minimum price cannot be above the selling price")]
    MinPriceAboveSelling,
}

/// The part of a suggested code before the sequence, with its trailing space:
/// vehicle type letter + category short code + model short code. The letter is
/// left out when the vehicles module is off (`None`, F04-BR-011).
#[must_use]
pub fn code_prefix(
    vehicle_type: Option<VehicleType>,
    category_short: &str,
    model_short: &str,
) -> String {
    let mut prefix = String::new();
    prefix.extend(vehicle_type.map(VehicleType::letter));
    prefix.push_str(category_short.trim());
    if !prefix.is_empty() {
        prefix.push(' ');
    }
    let model = model_short.trim();
    if !model.is_empty() {
        prefix.push_str(model);
        prefix.push(' ');
    }
    prefix
}

/// F04-FR-002: code suggestion = [`code_prefix`] + sequence, e.g.
/// `MCCO DI135 04`. The user may edit it.
pub fn suggest_code(
    vehicle_type: Option<VehicleType>,
    category_short: &str,
    model_short: &str,
    sequence: u32,
) -> String {
    let prefix = code_prefix(vehicle_type, category_short, model_short);
    format!("{prefix}{sequence:02}")
}

/// One vehicle an item fits: every vehicle, every model of a brand, or one
/// model (F04-FR-005).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Vehicle {
    Universal,
    AllModels { brand_id: i64 },
    Model { brand_id: i64, model_id: i64 },
}

/// F04-BR-006: no overlap. A repeated vehicle is kept once, Universal replaces
/// every other vehicle and "all models" of a brand replaces that brand's single
/// models. The chosen order is kept (F04-BR-009).
#[must_use]
pub fn normalise_vehicles(chosen: &[Vehicle]) -> Vec<Vehicle> {
    if chosen.contains(&Vehicle::Universal) {
        return vec![Vehicle::Universal];
    }
    let mut out: Vec<Vehicle> = Vec::with_capacity(chosen.len());
    for &v in chosen {
        let covered = matches!(v, Vehicle::Model { brand_id, .. }
            if chosen.contains(&Vehicle::AllModels { brand_id }));
        if !covered && !out.contains(&v) {
            out.push(v);
        }
    }
    out
}

/// F04-BR-002: selling price ≥ 0; minimum price ≤ selling price when set.
pub fn validate_prices(
    selling_price: Money,
    min_price: Option<Money>,
) -> Result<(), ItemPriceError> {
    if selling_price.cents() < 0 {
        return Err(ItemPriceError::NegativeSellingPrice);
    }
    if let Some(min) = min_price
        && min.cents() > selling_price.cents()
    {
        return Err(ItemPriceError::MinPriceAboveSelling);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f04_fr_002_code_suggestion_mcco_di135_04() {
        assert_eq!(
            suggest_code(Some(VehicleType::Motorcycle), "CCO", "DI135", 4),
            "MCCO DI135 04"
        );
        assert_eq!(
            suggest_code(Some(VehicleType::Motorcycle), "CCO", "DI135", 12),
            "MCCO DI135 12"
        );
        // General type with no model drops the model segment.
        assert_eq!(
            suggest_code(Some(VehicleType::General), "BRK", "", 7),
            "GBRK 07"
        );
    }

    #[test]
    fn f04_br_011_no_vehicle_letter_when_vehicles_are_off() {
        assert_eq!(suggest_code(None, "BRK", "", 7), "BRK 07");
        // A category without a short code leaves no leading space.
        assert_eq!(suggest_code(None, "", "", 7), "07");
        assert_eq!(code_prefix(None, "BRK", ""), "BRK ");
        assert_eq!(
            code_prefix(Some(VehicleType::Motorcycle), "CCO", "DI135"),
            "MCCO DI135 "
        );
    }

    const CT100: Vehicle = Vehicle::Model {
        brand_id: 1,
        model_id: 10,
    };
    const KING: Vehicle = Vehicle::Model {
        brand_id: 2,
        model_id: 20,
    };
    const ALL_BAJAJ: Vehicle = Vehicle::AllModels { brand_id: 1 };

    #[test]
    fn f04_br_006_repeated_vehicle_is_kept_once() {
        assert_eq!(normalise_vehicles(&[CT100, KING, CT100]), [CT100, KING]);
        assert_eq!(normalise_vehicles(&[ALL_BAJAJ, ALL_BAJAJ]), [ALL_BAJAJ]);
        assert_eq!(normalise_vehicles(&[]), []);
    }

    #[test]
    fn f04_br_006_universal_replaces_every_vehicle() {
        assert_eq!(
            normalise_vehicles(&[CT100, Vehicle::Universal, ALL_BAJAJ, Vehicle::Universal]),
            [Vehicle::Universal]
        );
    }

    #[test]
    fn f04_br_006_all_models_replaces_that_brands_models_only() {
        assert_eq!(
            normalise_vehicles(&[CT100, KING, ALL_BAJAJ]),
            [KING, ALL_BAJAJ]
        );
    }

    #[test]
    fn f04_br_009_chosen_order_is_kept() {
        assert_eq!(normalise_vehicles(&[KING, CT100]), [KING, CT100]);
    }

    #[test]
    fn f04_br_002_min_price_not_above_selling() {
        assert_eq!(
            validate_prices(Money::from_cents(-1), None),
            Err(ItemPriceError::NegativeSellingPrice)
        );
        assert_eq!(
            validate_prices(Money::from_cents(100), Some(Money::from_cents(150))),
            Err(ItemPriceError::MinPriceAboveSelling)
        );
        assert_eq!(
            validate_prices(Money::from_cents(100), Some(Money::from_cents(100))),
            Ok(())
        );
        assert_eq!(validate_prices(Money::from_cents(100), None), Ok(()));
        // Selling price 0 means "price entered at sale time" (F04-BR-004).
        assert_eq!(validate_prices(Money::ZERO, None), Ok(()));
    }
}
