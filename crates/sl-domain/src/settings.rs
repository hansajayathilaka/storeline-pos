use crate::price_code::PriceCodeKey;
use thiserror::Error;

/// The type of a setting and its validation rules (F02-FR-003).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingType {
    /// One of a fixed list of options.
    Enum,
    /// Basis points, 0..=10_000.
    Pct,
    /// Integer within `[min, max]`.
    Int {
        min: i64,
        max: i64,
    },
    Bool,
    /// Non-empty, strictly-increasing list of positive integers.
    IntList,
    /// Ten distinct letters (validated as a `PriceCodeKey`).
    PriceCodeKey,
    /// Free text (non-empty).
    Text,
}

/// A setting value in its static form (defaults and tests). Dynamic input
/// arrives in slice 3 via the contract layer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue {
    Str(&'static str),
    Int(i64),
    Bool(bool),
    IntList(&'static [i64]),
}

/// One entry of the settings catalogue (F02 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingSpec {
    pub key: &'static str,
    pub module: &'static str,
    pub ty: SettingType,
    pub default: SettingValue,
    pub options: &'static [&'static str],
    pub owner_only: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum SettingsError {
    #[error("setting `{key}`: expected one of {allowed:?}")]
    InvalidEnum {
        key: &'static str,
        allowed: &'static [&'static str],
    },
    #[error("setting `{key}`: value must be between {min} and {max}")]
    OutOfRange {
        key: &'static str,
        min: i64,
        max: i64,
    },
    #[error("setting `{key}`: value must be between 0 and 10000 basis points")]
    InvalidPercent { key: &'static str },
    #[error("setting `{key}`: expected a boolean")]
    InvalidBool { key: &'static str },
    #[error("setting `{key}`: expected a strictly increasing list of positive integers")]
    InvalidList { key: &'static str },
    #[error("setting `{key}`: not a valid price code key")]
    InvalidPriceCodeKey { key: &'static str },
    #[error("setting `{key}`: text must not be empty")]
    EmptyText { key: &'static str },
}

/// The fixed set of settings keys (F02 §4, plus the `backup.*` rows from F20).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum SettingKey {
    StockNegativePolicy,
    SalesPriceFloor,
    SalesMaxInvoiceDiscountPct,
    SalesInvoiceRounding,
    SalesCopiesCash,
    SalesCopiesCredit,
    SalesRequireMechanic,
    SalesMergeDuplicateLines,
    SalesCardPaymentsEnabled,
    PricingGroupDiscountsEnabled,
    PricingRetailRounding,
    CreditLimitPolicy,
    CreditDefaultDays,
    PayablesDefaultTermsDays,
    AgeingBuckets,
    ReturnsMaxDays,
    QuotationsValidDays,
    CommissionEnabled,
    LabelsPriceCodeKey,
    TaxEnabled,
    GlFiscalYearStartMonth,
    BackupAutoTime,
    BackupKeepDaily,
    BackupKeepWeekly,
    BackupKeepMonthly,
    SessionIdleMinutesCashier,
    SessionIdleMinutesOther,
}

impl SettingKey {
    pub const fn key(self) -> &'static str {
        match self {
            SettingKey::StockNegativePolicy => "stock.negative_policy",
            SettingKey::SalesPriceFloor => "sales.price_floor",
            SettingKey::SalesMaxInvoiceDiscountPct => "sales.max_invoice_discount_pct",
            SettingKey::SalesInvoiceRounding => "sales.invoice_rounding",
            SettingKey::SalesCopiesCash => "sales.copies_cash",
            SettingKey::SalesCopiesCredit => "sales.copies_credit",
            SettingKey::SalesRequireMechanic => "sales.require_mechanic",
            SettingKey::SalesMergeDuplicateLines => "sales.merge_duplicate_lines",
            SettingKey::SalesCardPaymentsEnabled => "sales.card_payments_enabled",
            SettingKey::PricingGroupDiscountsEnabled => "pricing.group_discounts_enabled",
            SettingKey::PricingRetailRounding => "pricing.retail_rounding",
            SettingKey::CreditLimitPolicy => "credit.limit_policy",
            SettingKey::CreditDefaultDays => "credit.default_days",
            SettingKey::PayablesDefaultTermsDays => "payables.default_terms_days",
            SettingKey::AgeingBuckets => "ageing.buckets",
            SettingKey::ReturnsMaxDays => "returns.max_days",
            SettingKey::QuotationsValidDays => "quotations.valid_days",
            SettingKey::CommissionEnabled => "commission.enabled",
            SettingKey::LabelsPriceCodeKey => "labels.price_code_key",
            SettingKey::TaxEnabled => "tax.enabled",
            SettingKey::GlFiscalYearStartMonth => "gl.fiscal_year_start_month",
            SettingKey::BackupAutoTime => "backup.auto_time",
            SettingKey::BackupKeepDaily => "backup.keep_daily",
            SettingKey::BackupKeepWeekly => "backup.keep_weekly",
            SettingKey::BackupKeepMonthly => "backup.keep_monthly",
            SettingKey::SessionIdleMinutesCashier => "session.idle_minutes.cashier",
            SettingKey::SessionIdleMinutesOther => "session.idle_minutes.other",
        }
    }

    pub fn spec(self) -> &'static SettingSpec {
        SETTINGS
            .iter()
            .find(|s| s.key == self.key())
            .unwrap_or_else(|| unreachable!("every SettingKey must be present in the catalogue"))
    }

    pub fn is_owner_only(self) -> bool {
        self.spec().owner_only
    }
}

const ENUM_ALLOW_WARN_BLOCK: &[&str] = &["ALLOW", "WARN", "BLOCK"];
const ENUM_PRICE_FLOOR: &[&str] = &["NONE", "LAST_COST", "FIFO_COST"];
const ENUM_INVOICE_ROUNDING: &[&str] = &["NONE", "RS1", "CENTS50"];
const ENUM_RETAIL_ROUNDING: &[&str] = &["NONE", "NEAREST_5"];

/// The full settings catalogue (F02 §4). Defaults are the launch values
/// (owner decisions D1–D13).
pub const SETTINGS: &[SettingSpec] = &[
    SettingSpec {
        key: "stock.negative_policy",
        module: "stock",
        ty: SettingType::Enum,
        default: SettingValue::Str("WARN"),
        options: ENUM_ALLOW_WARN_BLOCK,
        owner_only: false,
    },
    SettingSpec {
        key: "sales.price_floor",
        module: "sales",
        ty: SettingType::Enum,
        default: SettingValue::Str("LAST_COST"),
        options: ENUM_PRICE_FLOOR,
        owner_only: false,
    },
    SettingSpec {
        key: "sales.max_invoice_discount_pct",
        module: "sales",
        ty: SettingType::Pct,
        default: SettingValue::Int(1000),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "sales.invoice_rounding",
        module: "sales",
        ty: SettingType::Enum,
        default: SettingValue::Str("NONE"),
        options: ENUM_INVOICE_ROUNDING,
        owner_only: false,
    },
    SettingSpec {
        key: "sales.copies_cash",
        module: "sales",
        ty: SettingType::Int { min: 1, max: 10 },
        default: SettingValue::Int(1),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "sales.copies_credit",
        module: "sales",
        ty: SettingType::Int { min: 1, max: 10 },
        default: SettingValue::Int(2),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "sales.require_mechanic",
        module: "sales",
        ty: SettingType::Bool,
        default: SettingValue::Bool(false),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "sales.merge_duplicate_lines",
        module: "sales",
        ty: SettingType::Bool,
        default: SettingValue::Bool(false),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "sales.card_payments_enabled",
        module: "sales",
        ty: SettingType::Bool,
        default: SettingValue::Bool(true),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "pricing.group_discounts_enabled",
        module: "pricing",
        ty: SettingType::Bool,
        default: SettingValue::Bool(false),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "pricing.retail_rounding",
        module: "pricing",
        ty: SettingType::Enum,
        default: SettingValue::Str("NEAREST_5"),
        options: ENUM_RETAIL_ROUNDING,
        owner_only: false,
    },
    SettingSpec {
        key: "credit.limit_policy",
        module: "credit",
        ty: SettingType::Enum,
        default: SettingValue::Str("WARN"),
        options: ENUM_ALLOW_WARN_BLOCK,
        owner_only: false,
    },
    SettingSpec {
        key: "credit.default_days",
        module: "credit",
        ty: SettingType::Int { min: 0, max: 365 },
        default: SettingValue::Int(30),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "payables.default_terms_days",
        module: "payables",
        ty: SettingType::Int { min: 0, max: 365 },
        default: SettingValue::Int(30),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "ageing.buckets",
        module: "credit",
        ty: SettingType::IntList,
        default: SettingValue::IntList(&[30, 60, 90, 120]),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "returns.max_days",
        module: "sales",
        ty: SettingType::Int { min: 0, max: 365 },
        default: SettingValue::Int(0),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "quotations.valid_days",
        module: "sales",
        ty: SettingType::Int { min: 1, max: 365 },
        default: SettingValue::Int(7),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "commission.enabled",
        module: "commission",
        ty: SettingType::Bool,
        default: SettingValue::Bool(true),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "labels.price_code_key",
        module: "labels",
        ty: SettingType::PriceCodeKey,
        default: SettingValue::Str("BTUSHARIDK"),
        options: &[],
        owner_only: true,
    },
    SettingSpec {
        key: "tax.enabled",
        module: "tax",
        ty: SettingType::Bool,
        default: SettingValue::Bool(false),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "gl.fiscal_year_start_month",
        module: "gl",
        ty: SettingType::Int { min: 1, max: 12 },
        default: SettingValue::Int(4),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "backup.auto_time",
        module: "backup",
        ty: SettingType::Text,
        default: SettingValue::Str("13:00"),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "backup.keep_daily",
        module: "backup",
        ty: SettingType::Int { min: 0, max: 365 },
        default: SettingValue::Int(7),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "backup.keep_weekly",
        module: "backup",
        ty: SettingType::Int { min: 0, max: 120 },
        default: SettingValue::Int(4),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "backup.keep_monthly",
        module: "backup",
        ty: SettingType::Int { min: 0, max: 120 },
        default: SettingValue::Int(12),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "session.idle_minutes.cashier",
        module: "session",
        ty: SettingType::Int { min: 1, max: 1440 },
        default: SettingValue::Int(15),
        options: &[],
        owner_only: false,
    },
    SettingSpec {
        key: "session.idle_minutes.other",
        module: "session",
        ty: SettingType::Int { min: 1, max: 1440 },
        default: SettingValue::Int(60),
        options: &[],
        owner_only: false,
    },
];

impl SettingSpec {
    /// Validate a value against this setting's type (F02-FR-003).
    pub fn validate(&self, value: SettingValue) -> Result<(), SettingsError> {
        match self.ty {
            SettingType::Enum => match value {
                SettingValue::Str(s) if self.options.contains(&s) => Ok(()),
                _ => Err(SettingsError::InvalidEnum {
                    key: self.key,
                    allowed: self.options,
                }),
            },
            SettingType::Pct => match value {
                SettingValue::Int(v) if (0..=10_000).contains(&v) => Ok(()),
                _ => Err(SettingsError::InvalidPercent { key: self.key }),
            },
            SettingType::Int { min, max } => match value {
                SettingValue::Int(v) if (min..=max).contains(&v) => Ok(()),
                _ => Err(SettingsError::OutOfRange {
                    key: self.key,
                    min,
                    max,
                }),
            },
            SettingType::Bool => match value {
                SettingValue::Bool(_) => Ok(()),
                _ => Err(SettingsError::InvalidBool { key: self.key }),
            },
            SettingType::IntList => match value {
                SettingValue::IntList(list)
                    if !list.is_empty()
                        && list.iter().all(|&v| v > 0)
                        && list.windows(2).all(|w| w[0] < w[1]) =>
                {
                    Ok(())
                }
                _ => Err(SettingsError::InvalidList { key: self.key }),
            },
            SettingType::PriceCodeKey => match value {
                SettingValue::Str(s) if PriceCodeKey::parse(s).is_ok() => Ok(()),
                _ => Err(SettingsError::InvalidPriceCodeKey { key: self.key }),
            },
            SettingType::Text => match value {
                SettingValue::Str(s) if !s.trim().is_empty() => Ok(()),
                _ => Err(SettingsError::EmptyText { key: self.key }),
            },
        }
    }
}

/// All settings keys, in catalogue order.
pub fn all_keys() -> impl Iterator<Item = &'static SettingSpec> {
    SETTINGS.iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f02_fr_003_every_setting_has_default_and_validates() {
        for spec in SETTINGS {
            // Every setting validates against its own default.
            assert!(
                spec.validate(spec.default).is_ok(),
                "default for `{}` must validate",
                spec.key
            );
            // Every key must be present in the SettingKey enum.
            assert!(
                SETTINGS.iter().any(|s| s.key == spec.key),
                "duplicate or missing key `{}`",
                spec.key
            );
        }
        // No duplicate keys in the catalogue.
        let mut keys: Vec<&str> = SETTINGS.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SETTINGS.len(), "catalogue has duplicate keys");
    }

    #[test]
    fn f02_ac_003_price_code_key_is_owner_only() {
        assert!(SettingKey::LabelsPriceCodeKey.is_owner_only());
        assert!(!SettingKey::SalesCopiesCash.is_owner_only());
        assert!(!SettingKey::StockNegativePolicy.is_owner_only());
    }

    #[test]
    fn enum_validation() {
        let spec = SettingKey::StockNegativePolicy.spec();
        assert!(spec.validate(SettingValue::Str("WARN")).is_ok());
        assert!(spec.validate(SettingValue::Str("BLOCK")).is_ok());
        assert_eq!(
            spec.validate(SettingValue::Str("SOMETIMES")),
            Err(SettingsError::InvalidEnum {
                key: "stock.negative_policy",
                allowed: ENUM_ALLOW_WARN_BLOCK
            })
        );
    }

    #[test]
    fn range_validation() {
        let spec = SettingKey::GlFiscalYearStartMonth.spec();
        assert!(spec.validate(SettingValue::Int(4)).is_ok());
        assert!(spec.validate(SettingValue::Int(13)).is_err());
        assert!(spec.validate(SettingValue::Int(0)).is_err());
    }

    #[test]
    fn int_list_validation() {
        let spec = SettingKey::AgeingBuckets.spec();
        assert!(spec.validate(SettingValue::IntList(&[30, 60, 90])).is_ok());
        assert!(spec.validate(SettingValue::IntList(&[60, 30])).is_err());
        assert!(spec.validate(SettingValue::IntList(&[])).is_err());
        assert!(spec.validate(SettingValue::IntList(&[0, 30])).is_err());
    }

    #[test]
    fn price_code_key_validation() {
        let spec = SettingKey::LabelsPriceCodeKey.spec();
        assert!(spec.validate(SettingValue::Str("BTUSHARIDK")).is_ok());
        assert!(spec.validate(SettingValue::Str("AAAAAAAAAA")).is_err());
        assert!(spec.validate(SettingValue::Str("SHORT")).is_err());
    }
}
