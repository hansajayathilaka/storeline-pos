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

/// F04-FR-002: code suggestion = vehicle type letter + category short code +
/// model short code + sequence, e.g. `MCCO DI135 04`. The user may edit it.
pub fn suggest_code(
    vehicle_type: VehicleType,
    category_short: &str,
    model_short: &str,
    sequence: u32,
) -> String {
    let model = model_short.trim();
    if model.is_empty() {
        format!(
            "{}{} {:02}",
            vehicle_type.letter(),
            category_short.trim(),
            sequence
        )
    } else {
        format!(
            "{}{} {} {:02}",
            vehicle_type.letter(),
            category_short.trim(),
            model,
            sequence
        )
    }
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
            suggest_code(VehicleType::Motorcycle, "CCO", "DI135", 4),
            "MCCO DI135 04"
        );
        assert_eq!(
            suggest_code(VehicleType::Motorcycle, "CCO", "DI135", 12),
            "MCCO DI135 12"
        );
        // General type with no model drops the model segment.
        assert_eq!(suggest_code(VehicleType::General, "BRK", "", 7), "GBRK 07");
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
