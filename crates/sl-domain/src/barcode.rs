use crate::ids::ItemId;
use thiserror::Error;

/// Recognised barcode formats (F04-FR-004).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BarcodeKind {
    Ean13,
    Upc,
    Code128,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum BarcodeError {
    #[error("internal EAN-13 item id must be in 0..=99_999_999_999")]
    ItemIdOutOfRange,
}

/// EAN-13 check digit for the first 12 digits (the last of the 13 is the check).
pub fn ean13_check_digit(first_12: &[u8]) -> u8 {
    debug_assert_eq!(first_12.len(), 12);
    let mut sum = 0u32;
    for (i, &d) in first_12.iter().enumerate() {
        let weight = if i % 2 == 0 { 1 } else { 3 };
        sum += u32::from(d) * weight;
    }
    let check = (10 - (sum % 10)) % 10;
    check as u8
}

/// Internal EAN-13 barcode: prefix `2` + 11-digit item id + check digit
/// (F04-FR-004). The result is always 13 digits with a valid check digit.
/// Returns `ItemIdOutOfRange` for an id that does not fit in 11 digits.
pub fn internal_ean13(item_id: ItemId) -> Result<String, BarcodeError> {
    let id = item_id.get();
    if !(0..=99_999_999_999).contains(&id) {
        return Err(BarcodeError::ItemIdOutOfRange);
    }
    let mut digits = String::with_capacity(13);
    digits.push('2');
    digits.push_str(&format!("{id:011}"));
    let first_12: Vec<u8> = digits.bytes().map(|b| b - b'0').collect();
    let check = ean13_check_digit(&first_12);
    digits.push(char::from(b'0' + check));
    Ok(digits)
}

/// Classify a raw scan into EAN-13 / UPC / Code 128. Only all-digit strings of
/// length 13 or 12 are classified as EAN-13 / UPC; anything else is Code 128.
pub fn classify(code: &str) -> BarcodeKind {
    if code.chars().all(|c| c.is_ascii_digit()) {
        match code.len() {
            13 => BarcodeKind::Ean13,
            12 => BarcodeKind::Upc,
            _ => BarcodeKind::Code128,
        }
    } else {
        BarcodeKind::Code128
    }
}

/// Normalise a barcode for uniqueness comparison: strip separators (`-`, spaces),
/// upper-case letters. Two barcodes are the same if they normalise to the same
/// string (F04-AC-005).
pub fn normalise_barcode(code: &str) -> String {
    code.chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .map(|c| c.to_ascii_uppercase())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f04_fr_004_internal_ean13_valid_check_digit() {
        for id in [1, 42, 12345, 99_999_999_999] {
            let code = internal_ean13(ItemId::new(id)).unwrap();
            assert_eq!(code.len(), 13, "length for id {id}");
            assert!(code.starts_with('2'));
            let digits: Vec<u8> = code.bytes().map(|b| b - b'0').collect();
            let check = ean13_check_digit(&digits[..12]);
            assert_eq!(check, digits[12], "check digit for id {id}");
        }
    }

    #[test]
    fn f04_fr_004_internal_ean13_rejects_out_of_range_id() {
        assert_eq!(
            internal_ean13(ItemId::new(-1)),
            Err(BarcodeError::ItemIdOutOfRange)
        );
        assert_eq!(
            internal_ean13(ItemId::new(100_000_000_000)),
            Err(BarcodeError::ItemIdOutOfRange)
        );
    }

    #[test]
    fn f04_ac_005_barcode_normalised_for_uniqueness() {
        assert_eq!(normalise_barcode("479-1234-5678-9"), "479123456789");
        assert_eq!(normalise_barcode("479123456789"), "479123456789");
        assert_eq!(
            normalise_barcode("479 1234 5678 9"),
            normalise_barcode("479123456789")
        );
        assert_ne!(
            normalise_barcode("479123456789"),
            normalise_barcode("479123456788")
        );
    }

    #[test]
    fn classify_all_digit_only() {
        assert_eq!(classify("4791234567890"), BarcodeKind::Ean13);
        assert_eq!(classify("479123456789"), BarcodeKind::Upc);
        assert_eq!(classify("ABC-123"), BarcodeKind::Code128);
        // Dashes / separators mean the raw string is not an EAN/UPC scan.
        assert_eq!(classify("479-1234-5678-9"), BarcodeKind::Code128);
        assert_eq!(classify("479 123456789"), BarcodeKind::Code128);
        assert_eq!(classify("47912345678901"), BarcodeKind::Code128);
    }
}
