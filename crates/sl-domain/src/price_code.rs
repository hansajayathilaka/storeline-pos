use crate::money::Money;
use crate::pricing::retail_round;
use thiserror::Error;

/// The price-code key: 10 distinct letters mapped to digits 0–9 (F14-FR-005).
/// The default key is `BTUSHARIDK`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PriceCodeKey {
    letters: [char; 10],
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum PriceCodeError {
    #[error("price code key must be exactly 10 letters")]
    InvalidLength,
    #[error("price code key must contain 10 distinct letters")]
    DuplicateLetter,
    #[error("coded amount contains an unknown letter")]
    UnknownLetter,
}

impl PriceCodeKey {
    /// Parse and normalise (upper-case) a 10-letter key with distinct letters.
    pub fn parse(key: &str) -> Result<Self, PriceCodeError> {
        let upper: Vec<char> = key.trim().to_uppercase().chars().collect();
        if upper.len() != 10 {
            return Err(PriceCodeError::InvalidLength);
        }
        if !upper.iter().all(|c| c.is_ascii_uppercase()) {
            return Err(PriceCodeError::InvalidLength);
        }
        let mut letters = ['A'; 10];
        for (i, &c) in upper.iter().enumerate() {
            if upper[..i].contains(&c) {
                return Err(PriceCodeError::DuplicateLetter);
            }
            letters[i] = c;
        }
        Ok(Self { letters })
    }

    pub fn default_key() -> Self {
        Self::parse("BTUSHARIDK").unwrap_or_else(|_| unreachable!("default key is valid"))
    }

    /// F14-BR-001: each digit of `trunc(n)` replaced by its letter in the key.
    pub fn encode(&self, money: Money) -> String {
        let rupees = money.trunc_rupees().cents() / 100;
        let digits = rupees.to_string();
        digits
            .chars()
            .map(|c| self.letters[(c as u8 - b'0') as usize])
            .collect()
    }

    /// Coded selling price = code(retail_round(trunc(selling price))) (F14-BR-002).
    pub fn coded_selling_price(&self, money: Money) -> String {
        self.encode(retail_round(money))
    }

    /// Coded cost = code(trunc(unit cost)) (F14-BR-002).
    pub fn coded_cost(&self, money: Money) -> String {
        self.encode(money)
    }

    /// Reverse of `encode` for the decode helper (F14-FR-008).
    pub fn decode(&self, code: &str) -> Result<Money, PriceCodeError> {
        let mut digits = String::with_capacity(code.len());
        for c in code.chars() {
            let c = c.to_ascii_uppercase();
            let Some(pos) = self.letters.iter().position(|&l| l == c) else {
                return Err(PriceCodeError::UnknownLetter);
            };
            digits.push(char::from(b'0' + pos as u8));
        }
        if digits.is_empty() {
            return Ok(Money::ZERO);
        }
        let rupees: i64 = digits.parse().map_err(|_| PriceCodeError::UnknownLetter)?;
        Ok(Money::from_cents(rupees * 100))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use proptest::prelude::*;

    #[test]
    fn f14_fr_005_key_needs_ten_distinct_letters() {
        assert!(PriceCodeKey::parse("BTUSHARIDK").is_ok());
        // Lower-case is normalised.
        assert_eq!(
            PriceCodeKey::parse("btusharidk").unwrap(),
            PriceCodeKey::parse("BTUSHARIDK").unwrap()
        );
        // Duplicate letter.
        assert_eq!(
            PriceCodeKey::parse("BTUSHARIDD"),
            Err(PriceCodeError::DuplicateLetter)
        );
        // Wrong length.
        assert_eq!(
            PriceCodeKey::parse("BTUSHARID"),
            Err(PriceCodeError::InvalidLength)
        );
    }

    #[test]
    fn f14_ac_001_price_605_cost_450_reads_rba_hab() {
        let key = PriceCodeKey::parse("BTUSHARIDK").unwrap();
        assert_eq!(key.coded_selling_price(Money::from_cents(60500)), "RBA");
        assert_eq!(key.coded_cost(Money::from_cents(45000)), "HAB");
    }

    #[test]
    fn f14_ac_002_price_607_rounds_to_605_rba() {
        let key = PriceCodeKey::parse("BTUSHARIDK").unwrap();
        assert_eq!(key.coded_selling_price(Money::from_cents(60700)), "RBA");
    }

    #[test]
    fn decode_roundtrip() {
        let key = PriceCodeKey::parse("BTUSHARIDK").unwrap();
        assert_eq!(key.decode("RBA").unwrap(), Money::from_cents(60500));
        assert_eq!(key.decode("HAB").unwrap(), Money::from_cents(45000));
    }

    proptest! {
        #[test]
        fn f14_br_001_decode_encode_roundtrip(rupees in 0i64..1_000_000i64) {
            let key = PriceCodeKey::parse("BTUSHARIDK").unwrap();
            let money = Money::from_cents(rupees * 100);
            let encoded = key.encode(money);
            prop_assert_eq!(key.decode(&encoded).unwrap(), money);
        }
    }
}
