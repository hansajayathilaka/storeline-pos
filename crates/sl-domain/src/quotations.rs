//! F08 quotations and proforma invoices, and F09 insurance claim bills: the pure
//! rules that do not need the database (F08-FR-003, F08-AC-003, F08-FR-004).
//!
//! Neither document touches stock, receivables, the ledger or commission
//! (F08-BR-001, F09-FR-002). The only money rule here is the remaining quantity of a
//! quotation line after partial conversion.

use crate::date::DateYmd;

/// F08-FR-002: a quotation (`QT-`) or a proforma invoice (`PF-`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum QuotationKind {
    Quote,
    Proforma,
}

impl QuotationKind {
    /// The number series code (migration 0002): `QT` or `PF`.
    #[must_use]
    pub const fn series_code(self) -> &'static str {
        match self {
            Self::Quote => "QT",
            Self::Proforma => "PF",
        }
    }

    /// The title printed above the document.
    #[must_use]
    pub const fn title(self) -> &'static str {
        match self {
            Self::Quote => "QUOTATION",
            Self::Proforma => "PROFORMA INVOICE",
        }
    }

    /// Parses the stored text (`QUOTE` / `PROFORMA`).
    #[must_use]
    pub fn parse(text: &str) -> Option<Self> {
        match text {
            "QUOTE" => Some(Self::Quote),
            "PROFORMA" => Some(Self::Proforma),
            _ => None,
        }
    }

    /// The stored text.
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Quote => "QUOTE",
            Self::Proforma => "PROFORMA",
        }
    }
}

/// F08-AC-003: an issued quotation whose valid-until date is before today shows as
/// expired. EXPIRED is never stored; it is derived from ISSUED and the date.
#[must_use]
pub fn is_expired(status: &str, valid_until: DateYmd, today: DateYmd) -> bool {
    status == "ISSUED" && today.is_after(valid_until)
}

/// F08-FR-001: the default valid-until date is the business date plus
/// `quotations.valid_days`. `None` only if the date overflows.
#[must_use]
pub fn default_valid_until(business_date: DateYmd, valid_days: i64) -> Option<DateYmd> {
    business_date.add_days(valid_days)
}

/// Quantity of a quotation line still open for conversion (F08-FR-004). Never
/// negative: a converted quantity can equal the quoted quantity, not exceed it.
#[must_use]
pub const fn remaining_qty(qty: i64, converted_qty: i64) -> i64 {
    let left = qty - converted_qty;
    if left < 0 { 0 } else { left }
}

/// `true` when every line has been converted in full (the quotation becomes
/// CONVERTED, F08-FR-003).
pub fn fully_converted(lines: impl IntoIterator<Item = (i64, i64)>) -> bool {
    lines
        .into_iter()
        .all(|(qty, converted)| remaining_qty(qty, converted) == 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    #[test]
    fn f08_br_001_kinds_map_to_their_series_and_titles() {
        assert_eq!(QuotationKind::Quote.series_code(), "QT");
        assert_eq!(QuotationKind::Proforma.series_code(), "PF");
        assert_eq!(QuotationKind::Quote.title(), "QUOTATION");
        assert_eq!(
            QuotationKind::parse("PROFORMA"),
            Some(QuotationKind::Proforma)
        );
        assert_eq!(QuotationKind::parse("INVOICE"), None);
    }

    #[test]
    fn f08_ac_003_issued_quote_past_valid_until_is_expired() {
        let valid = d("2026-12-20");
        assert!(!is_expired("ISSUED", valid, d("2026-12-20")));
        assert!(is_expired("ISSUED", valid, d("2026-12-21")));
        assert!(!is_expired("DRAFT", valid, d("2026-12-21")));
        assert!(!is_expired("CONVERTED", valid, d("2026-12-21")));
    }

    #[test]
    fn f08_fr_001_valid_until_defaults_to_days_after_business_date() {
        assert_eq!(
            default_valid_until(d("2026-12-16"), 7).map(DateYmd::format),
            Some("2026-12-23".to_string())
        );
    }

    #[test]
    fn f08_fr_004_remaining_qty_never_goes_negative() {
        assert_eq!(remaining_qty(5_000, 2_000), 3_000);
        assert_eq!(remaining_qty(5_000, 5_000), 0);
        assert_eq!(remaining_qty(5_000, 6_000), 0);
        assert!(fully_converted([(1_000, 1_000), (2_000, 2_500)]));
        assert!(!fully_converted([(1_000, 1_000), (2_000, 1_999)]));
    }
}
