//! Unit, date and text conversions for the F22 data import (F22-FR-003).
//!
//! Legacy money, percentages and quantities are stored as doubles. They are rounded
//! through their decimal text (nine decimals, then half away from zero), so `2.675` is
//! `268` cents and not `267`, and no float arithmetic decides a rounding.

use sl_domain::code::{BusinessCode, CodeKind};
use sl_domain::date::DateYmd;
use std::collections::BTreeSet;

/// `value` × 10^`shift`, rounded half away from zero, as an integer.
///
/// Returns `None` for non-finite input or a result that does not fit in `i64`.
pub fn scaled_round(value: f64, shift: u32) -> Option<i64> {
    if !value.is_finite() || shift > 6 {
        return None;
    }
    let negative = value < 0.0;
    // Nine decimals hold every value the legacy files can carry (money has two).
    let text = format!("{:.9}", value.abs());
    let (int_part, frac) = text.split_once('.')?;
    let digits = format!("{int_part}{frac}");
    let point = int_part.len() + shift as usize;
    let mut padded = digits;
    while padded.len() < point + 1 {
        padded.push('0');
    }
    let head: i64 = padded.get(..point)?.parse().ok()?;
    let next = padded.as_bytes().get(point).copied().unwrap_or(b'0');
    let head = if next >= b'5' {
        head.checked_add(1)?
    } else {
        head
    };
    Some(if negative { -head } else { head })
}

/// Rupees (a double) to cents.
pub fn cents(rupees: f64) -> Option<i64> {
    scaled_round(rupees, 2)
}

/// A percentage (a double, e.g. `12.5`) to basis points (`1250`).
pub fn basis_points(percent: f64) -> Option<i64> {
    scaled_round(percent, 2)
}

/// A quantity in whole units (a double) to thousandths.
pub fn thousandths(units: f64) -> Option<i64> {
    scaled_round(units, 3)
}

/// A legacy `dd-mm-yy` date. Two-digit years up to 50 mean 20yy, above 50 mean 19yy.
pub fn legacy_date(raw: &str) -> Option<DateYmd> {
    let parts: Vec<&str> = raw.trim().split('-').collect();
    let [day, month, yy] = parts.as_slice() else {
        return None;
    };
    if yy.len() != 2 || !yy.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let day: u8 = day.parse().ok()?;
    let month: u8 = month.parse().ok()?;
    let yy: i32 = yy.parse().ok()?;
    let year = if yy <= 50 { 2000 + yy } else { 1900 + yy };
    DateYmd::from_ymd(year, month, day).ok()
}

/// Characters that never belong in a name or code: control characters, box drawing
/// and block elements (CP437 leftovers), and the replacement character.
pub fn is_junk(c: char) -> bool {
    c.is_control() || ('\u{2500}'..='\u{259F}').contains(&c) || c == '\u{FFFD}'
}

/// True when the text carries characters that [`clean_text`] would remove.
pub fn has_junk(text: &str) -> bool {
    text.chars().any(is_junk)
}

/// Remove junk characters, turn non-breaking spaces into spaces, collapse runs of
/// spaces and trim.
pub fn clean_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        if is_junk(c) {
            continue;
        }
        let c = if c.is_whitespace() { ' ' } else { c };
        if c == ' ' && out.ends_with(' ') {
            continue;
        }
        out.push(c);
    }
    out.trim().to_string()
}

/// The outcome of normalising one business code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Code {
    /// A valid code in its stored form. `changed` is true when it differs from the
    /// trimmed legacy text.
    Valid { value: String, changed: bool },
    /// No valid code can be made. The text explains why.
    Invalid(String),
}

/// Normalise a legacy code for `kind` (F22-FR-003, data-conventions §6).
///
/// Junk is removed, the text is upper-cased, `/` and `\` become `-`, and characters the
/// code kind does not allow are dropped. Party codes keep no spaces, so spaces become
/// `-`; item codes keep their spaces.
pub fn normalise_code(raw: &str, kind: CodeKind) -> Code {
    let cleaned = clean_text(raw).to_uppercase();
    let mut text = String::with_capacity(cleaned.len());
    for c in cleaned.chars() {
        let mapped = match c {
            '/' | '\\' => '-',
            ' ' if kind != CodeKind::Item => '-',
            other => other,
        };
        let allowed = mapped.is_ascii_uppercase()
            || mapped.is_ascii_digit()
            || mapped == '-'
            || mapped == '.'
            || (mapped == ' ' && kind == CodeKind::Item);
        if allowed {
            text.push(mapped);
        }
    }
    match BusinessCode::parse(kind, &text) {
        Ok(code) => Code::Valid {
            changed: code.as_str() != raw.trim(),
            value: code.as_str().to_string(),
        },
        Err(e) => Code::Invalid(e.to_string()),
    }
}

/// Short code for a category: at most eight upper-case letters or digits from the
/// name, with a numeric suffix when the code is already taken.
pub fn short_code(name: &str, taken: &mut BTreeSet<String>) -> String {
    let base: String = name
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .take(8)
        .collect();
    let base = if base.is_empty() {
        "CAT".to_string()
    } else {
        base
    };
    let mut candidate = base.clone();
    let mut n = 2;
    while taken.contains(&candidate) {
        let suffix = n.to_string();
        let keep = 8 - suffix.len();
        candidate = format!("{}{suffix}", base.chars().take(keep).collect::<String>());
        n += 1;
    }
    taken.insert(candidate.clone());
    candidate
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f22_fr_003_money_rounds_half_away_from_zero_on_decimal_text() {
        assert_eq!(cents(2.675), Some(268));
        assert_eq!(cents(0.125), Some(13));
        assert_eq!(cents(1234.5), Some(123_450));
        assert_eq!(cents(-0.5), Some(-50));
        assert_eq!(cents(-0.005), Some(-1));
        assert_eq!(cents(100.0), Some(10_000));
        assert_eq!(cents(f64::NAN), None);
        assert_eq!(cents(f64::INFINITY), None);
    }

    #[test]
    fn f22_fr_003_percent_to_basis_points_and_quantity_to_thousandths() {
        assert_eq!(basis_points(12.5), Some(1250));
        assert_eq!(basis_points(550.0), Some(55_000));
        assert_eq!(basis_points(0.005), Some(1));
        assert_eq!(thousandths(3.0), Some(3000));
        assert_eq!(thousandths(0.0), Some(0));
    }

    #[test]
    fn f22_fr_003_legacy_dates_use_the_pivot_year() {
        let fmt = |d: Option<DateYmd>| d.map(DateYmd::format);
        assert_eq!(fmt(legacy_date("21-05-11")).as_deref(), Some("2011-05-21"));
        assert_eq!(fmt(legacy_date("01-01-50")).as_deref(), Some("2050-01-01"));
        assert_eq!(fmt(legacy_date("01-01-51")).as_deref(), Some("1951-01-01"));
        assert!(legacy_date("00-12-12").is_none());
        assert!(legacy_date("34-10-15").is_none());
        assert!(legacy_date("21-05-2011").is_none());
        assert!(legacy_date("").is_none());
    }

    #[test]
    fn f22_fr_003_text_cleanup_strips_box_characters_and_collapses_spaces() {
        assert_eq!(clean_text("  ABC\u{2500}\u{2502}  DEF\u{0014} "), "ABC DEF");
        assert_eq!(clean_text("A\u{00A0}\u{00A0}B"), "A B");
        assert!(has_junk("x\u{2551}"));
        assert!(!has_junk("plain text"));
    }

    #[test]
    fn f22_fr_003_item_codes_keep_spaces_and_turn_slashes_into_dashes() {
        assert_eq!(
            normalise_code(" 9 9/9 9 ", CodeKind::Item),
            Code::Valid {
                value: "9 9-9 9".into(),
                changed: true
            }
        );
        assert_eq!(
            normalise_code("mbrk ct100", CodeKind::Item),
            Code::Valid {
                value: "MBRK CT100".into(),
                changed: true
            }
        );
        assert_eq!(
            normalise_code("MCCO DI135 04", CodeKind::Item),
            Code::Valid {
                value: "MCCO DI135 04".into(),
                changed: false
            }
        );
        // Characters outside the code set are dropped, not guessed.
        assert_eq!(
            normalise_code("AB#12", CodeKind::Item),
            Code::Valid {
                value: "AB12".into(),
                changed: true
            }
        );
    }

    #[test]
    fn f22_fr_003_party_codes_turn_spaces_into_dashes() {
        assert_eq!(
            normalise_code("A A", CodeKind::Supplier),
            Code::Valid {
                value: "A-A".into(),
                changed: true
            }
        );
        assert_eq!(
            normalise_code("a0001", CodeKind::Customer),
            Code::Valid {
                value: "A0001".into(),
                changed: true
            }
        );
        assert!(matches!(
            normalise_code("  ", CodeKind::Customer),
            Code::Invalid(_)
        ));
        assert!(matches!(
            normalise_code(&"X".repeat(21), CodeKind::Customer),
            Code::Invalid(_)
        ));
    }

    #[test]
    fn f22_fr_003_short_codes_are_unique_and_at_most_eight_characters() {
        let mut taken = BTreeSet::new();
        assert_eq!(short_code("Brake Shoe", &mut taken), "BRAKESHO");
        assert_eq!(short_code("Brake-Shoe", &mut taken), "BRAKESH2");
        assert_eq!(short_code("!!", &mut taken), "CAT");
        assert!(short_code(&"W".repeat(30), &mut taken).len() <= 8);
    }
}
