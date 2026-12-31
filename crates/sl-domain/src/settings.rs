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
    /// `HH:MM` wall-clock time (F20 §4 `backup.auto_time`).
    Time,
    /// Free text (non-empty).
    Text,
    /// An absolute folder path, or empty for "not set" (F20-FR-004 extra backup targets).
    Folder,
}

/// A setting value borrowed from its source: `'static` for catalogue defaults,
/// shorter for values decoded from a request or the `settings` table.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SettingValue<'a> {
    Str(&'a str),
    Int(i64),
    Bool(bool),
    IntList(&'a [i64]),
}

/// One entry of the settings catalogue (F02 §4).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingSpec {
    pub key: &'static str,
    pub module: &'static str,
    pub ty: SettingType,
    pub default: SettingValue<'static>,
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
    #[error("setting `{key}`: expected a time in HH:MM (24-hour) format")]
    InvalidTime { key: &'static str },
    #[error("setting `{key}`: text must not be empty")]
    EmptyText { key: &'static str },
    #[error("setting `{key}`: a folder must be empty or a full path, at most 260 characters")]
    InvalidFolder { key: &'static str },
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
    TaxPriceBasis,
    TaxInvoiceMode,
    TaxEffectiveFrom,
    GlFiscalYearStartMonth,
    GlYearCloseDrawingsToCapital,
    BackupAutoTime,
    BackupKeepDaily,
    BackupKeepWeekly,
    BackupKeepMonthly,
    BackupExtraFolder1,
    BackupExtraFolder2,
    SessionIdleMinutesCashier,
    SessionIdleMinutesOther,
    ModulesVehicles,
    ModulesMechanics,
    ModulesInsurance,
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
            SettingKey::TaxPriceBasis => "tax.price_basis",
            SettingKey::TaxInvoiceMode => "tax.invoice_mode",
            SettingKey::TaxEffectiveFrom => "tax.effective_from",
            SettingKey::GlFiscalYearStartMonth => "gl.fiscal_year_start_month",
            SettingKey::GlYearCloseDrawingsToCapital => "gl.year_close.drawings_to_capital",
            SettingKey::BackupAutoTime => "backup.auto_time",
            SettingKey::BackupKeepDaily => "backup.keep_daily",
            SettingKey::BackupKeepWeekly => "backup.keep_weekly",
            SettingKey::BackupKeepMonthly => "backup.keep_monthly",
            SettingKey::BackupExtraFolder1 => "backup.extra_folder_1",
            SettingKey::BackupExtraFolder2 => "backup.extra_folder_2",
            SettingKey::SessionIdleMinutesCashier => "session.idle_minutes.cashier",
            SettingKey::SessionIdleMinutesOther => "session.idle_minutes.other",
            SettingKey::ModulesVehicles => "modules.vehicles",
            SettingKey::ModulesMechanics => "modules.mechanics",
            SettingKey::ModulesInsurance => "modules.insurance",
        }
    }

    /// Every key, in catalogue order.
    pub const ALL: &'static [SettingKey] = &[
        SettingKey::StockNegativePolicy,
        SettingKey::SalesPriceFloor,
        SettingKey::SalesMaxInvoiceDiscountPct,
        SettingKey::SalesInvoiceRounding,
        SettingKey::SalesCopiesCash,
        SettingKey::SalesCopiesCredit,
        SettingKey::SalesRequireMechanic,
        SettingKey::SalesMergeDuplicateLines,
        SettingKey::SalesCardPaymentsEnabled,
        SettingKey::PricingGroupDiscountsEnabled,
        SettingKey::PricingRetailRounding,
        SettingKey::CreditLimitPolicy,
        SettingKey::CreditDefaultDays,
        SettingKey::PayablesDefaultTermsDays,
        SettingKey::AgeingBuckets,
        SettingKey::ReturnsMaxDays,
        SettingKey::QuotationsValidDays,
        SettingKey::CommissionEnabled,
        SettingKey::LabelsPriceCodeKey,
        SettingKey::TaxEnabled,
        SettingKey::TaxPriceBasis,
        SettingKey::TaxInvoiceMode,
        SettingKey::TaxEffectiveFrom,
        SettingKey::GlFiscalYearStartMonth,
        SettingKey::GlYearCloseDrawingsToCapital,
        SettingKey::BackupAutoTime,
        SettingKey::BackupKeepDaily,
        SettingKey::BackupKeepWeekly,
        SettingKey::BackupKeepMonthly,
        SettingKey::BackupExtraFolder1,
        SettingKey::BackupExtraFolder2,
        SettingKey::SessionIdleMinutesCashier,
        SettingKey::SessionIdleMinutesOther,
        SettingKey::ModulesVehicles,
        SettingKey::ModulesMechanics,
        SettingKey::ModulesInsurance,
    ];

    /// The catalogue entry for this key. Match-based (exhaustive), so a missing
    /// spec is a compile error, never a runtime panic.
    pub fn spec(self) -> &'static SettingSpec {
        match self {
            SettingKey::StockNegativePolicy => &STOCK_NEGATIVE_POLICY,
            SettingKey::SalesPriceFloor => &SALES_PRICE_FLOOR,
            SettingKey::SalesMaxInvoiceDiscountPct => &SALES_MAX_INVOICE_DISCOUNT_PCT,
            SettingKey::SalesInvoiceRounding => &SALES_INVOICE_ROUNDING,
            SettingKey::SalesCopiesCash => &SALES_COPIES_CASH,
            SettingKey::SalesCopiesCredit => &SALES_COPIES_CREDIT,
            SettingKey::SalesRequireMechanic => &SALES_REQUIRE_MECHANIC,
            SettingKey::SalesMergeDuplicateLines => &SALES_MERGE_DUPLICATE_LINES,
            SettingKey::SalesCardPaymentsEnabled => &SALES_CARD_PAYMENTS_ENABLED,
            SettingKey::PricingGroupDiscountsEnabled => &PRICING_GROUP_DISCOUNTS_ENABLED,
            SettingKey::PricingRetailRounding => &PRICING_RETAIL_ROUNDING,
            SettingKey::CreditLimitPolicy => &CREDIT_LIMIT_POLICY,
            SettingKey::CreditDefaultDays => &CREDIT_DEFAULT_DAYS,
            SettingKey::PayablesDefaultTermsDays => &PAYABLES_DEFAULT_TERMS_DAYS,
            SettingKey::AgeingBuckets => &AGEING_BUCKETS,
            SettingKey::ReturnsMaxDays => &RETURNS_MAX_DAYS,
            SettingKey::QuotationsValidDays => &QUOTATIONS_VALID_DAYS,
            SettingKey::CommissionEnabled => &COMMISSION_ENABLED,
            SettingKey::LabelsPriceCodeKey => &LABELS_PRICE_CODE_KEY,
            SettingKey::TaxEnabled => &TAX_ENABLED,
            SettingKey::TaxPriceBasis => &TAX_PRICE_BASIS,
            SettingKey::TaxInvoiceMode => &TAX_INVOICE_MODE,
            SettingKey::TaxEffectiveFrom => &TAX_EFFECTIVE_FROM,
            SettingKey::GlFiscalYearStartMonth => &GL_FISCAL_YEAR_START_MONTH,
            SettingKey::GlYearCloseDrawingsToCapital => &GL_YEAR_CLOSE_DRAWINGS_TO_CAPITAL,
            SettingKey::BackupAutoTime => &BACKUP_AUTO_TIME,
            SettingKey::BackupKeepDaily => &BACKUP_KEEP_DAILY,
            SettingKey::BackupKeepWeekly => &BACKUP_KEEP_WEEKLY,
            SettingKey::BackupKeepMonthly => &BACKUP_KEEP_MONTHLY,
            SettingKey::BackupExtraFolder1 => &BACKUP_EXTRA_FOLDER_1,
            SettingKey::BackupExtraFolder2 => &BACKUP_EXTRA_FOLDER_2,
            SettingKey::SessionIdleMinutesCashier => &SESSION_IDLE_MINUTES_CASHIER,
            SettingKey::SessionIdleMinutesOther => &SESSION_IDLE_MINUTES_OTHER,
            SettingKey::ModulesVehicles => &MODULES_VEHICLES,
            SettingKey::ModulesMechanics => &MODULES_MECHANICS,
            SettingKey::ModulesInsurance => &MODULES_INSURANCE,
        }
    }

    pub fn is_owner_only(self) -> bool {
        self.spec().owner_only
    }

    /// Look a key up by its dotted name.
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.iter().copied().find(|k| k.key() == key)
    }
}

const ENUM_TAX_BASIS: &[&str] = &["INCLUSIVE", "EXCLUSIVE"];
const ENUM_TAX_INVOICE_MODE: &[&str] = &["ALL", "ON_REQUEST"];
const ENUM_ALLOW_WARN_BLOCK: &[&str] = &["ALLOW", "WARN", "BLOCK"];
const ENUM_NONE_WARN_BLOCK: &[&str] = &["NONE", "WARN", "BLOCK"];
const ENUM_PRICE_FLOOR: &[&str] = &["NONE", "LAST_COST", "FIFO_COST"];
const ENUM_INVOICE_ROUNDING: &[&str] = &["NONE", "RS1", "CENTS50"];
const ENUM_RETAIL_ROUNDING: &[&str] = &["NONE", "NEAREST_5"];

const STOCK_NEGATIVE_POLICY: SettingSpec = SettingSpec {
    key: "stock.negative_policy",
    module: "stock",
    ty: SettingType::Enum,
    default: SettingValue::Str("WARN"),
    options: ENUM_ALLOW_WARN_BLOCK,
    owner_only: false,
};
const SALES_PRICE_FLOOR: SettingSpec = SettingSpec {
    key: "sales.price_floor",
    module: "sales",
    ty: SettingType::Enum,
    default: SettingValue::Str("LAST_COST"),
    options: ENUM_PRICE_FLOOR,
    owner_only: false,
};
const SALES_MAX_INVOICE_DISCOUNT_PCT: SettingSpec = SettingSpec {
    key: "sales.max_invoice_discount_pct",
    module: "sales",
    ty: SettingType::Pct,
    default: SettingValue::Int(1000),
    options: &[],
    owner_only: false,
};
const SALES_INVOICE_ROUNDING: SettingSpec = SettingSpec {
    key: "sales.invoice_rounding",
    module: "sales",
    ty: SettingType::Enum,
    default: SettingValue::Str("NONE"),
    options: ENUM_INVOICE_ROUNDING,
    owner_only: false,
};
const SALES_COPIES_CASH: SettingSpec = SettingSpec {
    key: "sales.copies_cash",
    module: "sales",
    ty: SettingType::Int { min: 1, max: 10 },
    default: SettingValue::Int(1),
    options: &[],
    owner_only: false,
};
const SALES_COPIES_CREDIT: SettingSpec = SettingSpec {
    key: "sales.copies_credit",
    module: "sales",
    ty: SettingType::Int { min: 1, max: 10 },
    default: SettingValue::Int(2),
    options: &[],
    owner_only: false,
};
const SALES_REQUIRE_MECHANIC: SettingSpec = SettingSpec {
    key: "sales.require_mechanic",
    module: "sales",
    ty: SettingType::Bool,
    default: SettingValue::Bool(false),
    options: &[],
    owner_only: false,
};
const SALES_MERGE_DUPLICATE_LINES: SettingSpec = SettingSpec {
    key: "sales.merge_duplicate_lines",
    module: "sales",
    ty: SettingType::Bool,
    default: SettingValue::Bool(false),
    options: &[],
    owner_only: false,
};
const SALES_CARD_PAYMENTS_ENABLED: SettingSpec = SettingSpec {
    key: "sales.card_payments_enabled",
    module: "sales",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: false,
};
const PRICING_GROUP_DISCOUNTS_ENABLED: SettingSpec = SettingSpec {
    key: "pricing.group_discounts_enabled",
    module: "pricing",
    ty: SettingType::Bool,
    default: SettingValue::Bool(false),
    options: &[],
    owner_only: false,
};
const PRICING_RETAIL_ROUNDING: SettingSpec = SettingSpec {
    key: "pricing.retail_rounding",
    module: "pricing",
    ty: SettingType::Enum,
    default: SettingValue::Str("NEAREST_5"),
    options: ENUM_RETAIL_ROUNDING,
    owner_only: false,
};
const CREDIT_LIMIT_POLICY: SettingSpec = SettingSpec {
    key: "credit.limit_policy",
    module: "credit",
    ty: SettingType::Enum,
    default: SettingValue::Str("WARN"),
    options: ENUM_NONE_WARN_BLOCK,
    owner_only: false,
};
const CREDIT_DEFAULT_DAYS: SettingSpec = SettingSpec {
    key: "credit.default_days",
    module: "credit",
    ty: SettingType::Int { min: 0, max: 365 },
    default: SettingValue::Int(30),
    options: &[],
    owner_only: false,
};
const PAYABLES_DEFAULT_TERMS_DAYS: SettingSpec = SettingSpec {
    key: "payables.default_terms_days",
    module: "payables",
    ty: SettingType::Int { min: 0, max: 365 },
    default: SettingValue::Int(30),
    options: &[],
    owner_only: false,
};
const AGEING_BUCKETS: SettingSpec = SettingSpec {
    key: "ageing.buckets",
    module: "credit",
    ty: SettingType::IntList,
    default: SettingValue::IntList(&[30, 60, 90, 120]),
    options: &[],
    owner_only: false,
};
const RETURNS_MAX_DAYS: SettingSpec = SettingSpec {
    key: "returns.max_days",
    module: "sales",
    ty: SettingType::Int { min: 0, max: 365 },
    default: SettingValue::Int(0),
    options: &[],
    owner_only: false,
};
const QUOTATIONS_VALID_DAYS: SettingSpec = SettingSpec {
    key: "quotations.valid_days",
    module: "sales",
    ty: SettingType::Int { min: 1, max: 365 },
    default: SettingValue::Int(7),
    options: &[],
    owner_only: false,
};
const COMMISSION_ENABLED: SettingSpec = SettingSpec {
    key: "commission.enabled",
    module: "commission",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: false,
};
const LABELS_PRICE_CODE_KEY: SettingSpec = SettingSpec {
    key: "labels.price_code_key",
    module: "labels",
    ty: SettingType::PriceCodeKey,
    default: SettingValue::Str("BTUSHARIDK"),
    options: &[],
    owner_only: true,
};
const TAX_ENABLED: SettingSpec = SettingSpec {
    key: "tax.enabled",
    module: "tax",
    ty: SettingType::Bool,
    default: SettingValue::Bool(false),
    options: &[],
    owner_only: false,
};
const TAX_PRICE_BASIS: SettingSpec = SettingSpec {
    key: "tax.price_basis",
    module: "tax",
    ty: SettingType::Enum,
    default: SettingValue::Str("INCLUSIVE"),
    options: ENUM_TAX_BASIS,
    owner_only: false,
};
const TAX_INVOICE_MODE: SettingSpec = SettingSpec {
    key: "tax.invoice_mode",
    module: "tax",
    ty: SettingType::Enum,
    default: SettingValue::Str("ON_REQUEST"),
    options: ENUM_TAX_INVOICE_MODE,
    owner_only: false,
};
/// The date the tax engine starts (`yyyy-mm-dd`); documents dated before it carry no tax.
/// Set by `tax_enable` (F17-FR-009); until then the default is harmless because tax is off.
const TAX_EFFECTIVE_FROM: SettingSpec = SettingSpec {
    key: "tax.effective_from",
    module: "tax",
    ty: SettingType::Text,
    default: SettingValue::Str("2000-01-01"),
    options: &[],
    owner_only: false,
};
const GL_FISCAL_YEAR_START_MONTH: SettingSpec = SettingSpec {
    key: "gl.fiscal_year_start_month",
    module: "gl",
    ty: SettingType::Int { min: 1, max: 12 },
    default: SettingValue::Int(4),
    options: &[],
    owner_only: false,
};
const GL_YEAR_CLOSE_DRAWINGS_TO_CAPITAL: SettingSpec = SettingSpec {
    key: "gl.year_close.drawings_to_capital",
    module: "gl",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: true,
};
const BACKUP_AUTO_TIME: SettingSpec = SettingSpec {
    key: "backup.auto_time",
    module: "backup",
    ty: SettingType::Time,
    default: SettingValue::Str("13:00"),
    options: &[],
    owner_only: true,
};
const BACKUP_KEEP_DAILY: SettingSpec = SettingSpec {
    key: "backup.keep_daily",
    module: "backup",
    ty: SettingType::Int { min: 0, max: 365 },
    default: SettingValue::Int(7),
    options: &[],
    owner_only: true,
};
const BACKUP_KEEP_WEEKLY: SettingSpec = SettingSpec {
    key: "backup.keep_weekly",
    module: "backup",
    ty: SettingType::Int { min: 0, max: 120 },
    default: SettingValue::Int(4),
    options: &[],
    owner_only: true,
};
const BACKUP_EXTRA_FOLDER_1: SettingSpec = SettingSpec {
    key: "backup.extra_folder_1",
    module: "backup",
    ty: SettingType::Folder,
    default: SettingValue::Str(""),
    options: &[],
    owner_only: true,
};
const BACKUP_EXTRA_FOLDER_2: SettingSpec = SettingSpec {
    key: "backup.extra_folder_2",
    module: "backup",
    ty: SettingType::Folder,
    default: SettingValue::Str(""),
    options: &[],
    owner_only: true,
};
const BACKUP_KEEP_MONTHLY: SettingSpec = SettingSpec {
    key: "backup.keep_monthly",
    module: "backup",
    ty: SettingType::Int { min: 0, max: 120 },
    default: SettingValue::Int(12),
    options: &[],
    owner_only: true,
};
const SESSION_IDLE_MINUTES_CASHIER: SettingSpec = SettingSpec {
    key: "session.idle_minutes.cashier",
    module: "session",
    ty: SettingType::Int { min: 1, max: 1440 },
    default: SettingValue::Int(15),
    options: &[],
    owner_only: false,
};
const SESSION_IDLE_MINUTES_OTHER: SettingSpec = SettingSpec {
    key: "session.idle_minutes.other",
    module: "session",
    ty: SettingType::Int { min: 1, max: 1440 },
    default: SettingValue::Int(60),
    options: &[],
    owner_only: false,
};
/// The shop sells parts by vehicle. Off: suggested item codes have no vehicle letter (F04-BR-011).
const MODULES_VEHICLES: SettingSpec = SettingSpec {
    key: "modules.vehicles",
    module: "modules",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: false,
};
/// The shop works with mechanics. Off: no new mechanic can be added (F15-BR-006).
const MODULES_MECHANICS: SettingSpec = SettingSpec {
    key: "modules.mechanics",
    module: "modules",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: false,
};
/// The shop makes insurance claim bills. Off: no new bill can be made (F09-BR-001).
const MODULES_INSURANCE: SettingSpec = SettingSpec {
    key: "modules.insurance",
    module: "modules",
    ty: SettingType::Bool,
    default: SettingValue::Bool(true),
    options: &[],
    owner_only: false,
};

/// The full settings catalogue (F02 §4), in catalogue order. Defaults are the
/// launch values (owner decisions D1–D13).
pub const SETTINGS: &[SettingSpec] = &[
    STOCK_NEGATIVE_POLICY,
    SALES_PRICE_FLOOR,
    SALES_MAX_INVOICE_DISCOUNT_PCT,
    SALES_INVOICE_ROUNDING,
    SALES_COPIES_CASH,
    SALES_COPIES_CREDIT,
    SALES_REQUIRE_MECHANIC,
    SALES_MERGE_DUPLICATE_LINES,
    SALES_CARD_PAYMENTS_ENABLED,
    PRICING_GROUP_DISCOUNTS_ENABLED,
    PRICING_RETAIL_ROUNDING,
    CREDIT_LIMIT_POLICY,
    CREDIT_DEFAULT_DAYS,
    PAYABLES_DEFAULT_TERMS_DAYS,
    AGEING_BUCKETS,
    RETURNS_MAX_DAYS,
    QUOTATIONS_VALID_DAYS,
    COMMISSION_ENABLED,
    LABELS_PRICE_CODE_KEY,
    TAX_ENABLED,
    TAX_PRICE_BASIS,
    TAX_INVOICE_MODE,
    TAX_EFFECTIVE_FROM,
    GL_FISCAL_YEAR_START_MONTH,
    GL_YEAR_CLOSE_DRAWINGS_TO_CAPITAL,
    BACKUP_AUTO_TIME,
    BACKUP_KEEP_DAILY,
    BACKUP_KEEP_WEEKLY,
    BACKUP_KEEP_MONTHLY,
    BACKUP_EXTRA_FOLDER_1,
    BACKUP_EXTRA_FOLDER_2,
    SESSION_IDLE_MINUTES_CASHIER,
    SESSION_IDLE_MINUTES_OTHER,
    MODULES_VEHICLES,
    MODULES_MECHANICS,
    MODULES_INSURANCE,
];

fn is_valid_hh_mm(s: &str) -> bool {
    let b = s.as_bytes();
    b.len() == 5
        && b[2] == b':'
        && b[0].is_ascii_digit()
        && b[1].is_ascii_digit()
        && b[3].is_ascii_digit()
        && b[4].is_ascii_digit()
        && (b[0] - b'0') * 10 + (b[1] - b'0') <= 23
        && (b[3] - b'0') * 10 + (b[4] - b'0') <= 59
}

impl SettingSpec {
    /// Validate a value against this setting's type (F02-FR-003).
    pub fn validate(&self, value: SettingValue<'_>) -> Result<(), SettingsError> {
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
            SettingType::Time => match value {
                SettingValue::Str(s) if is_valid_hh_mm(s) => Ok(()),
                _ => Err(SettingsError::InvalidTime { key: self.key }),
            },
            SettingType::Text => match value {
                SettingValue::Str(s) if !s.trim().is_empty() => Ok(()),
                _ => Err(SettingsError::EmptyText { key: self.key }),
            },
            SettingType::Folder => match value {
                SettingValue::Str(s) if is_valid_folder(s) => Ok(()),
                _ => Err(SettingsError::InvalidFolder { key: self.key }),
            },
        }
    }
}

/// F20-FR-004: a folder setting is empty (not set) or an absolute path (Unix `/…`,
/// Windows `C:\…` or `\\server\share`), at most 260 characters.
#[must_use]
pub fn is_valid_folder(text: &str) -> bool {
    let t = text.trim();
    if t.is_empty() {
        return true;
    }
    if t.chars().count() > 260 || t.chars().any(char::is_control) {
        return false;
    }
    let bytes = t.as_bytes();
    let windows_drive = bytes.len() >= 3
        && bytes[0].is_ascii_alphabetic()
        && bytes[1] == b':'
        && (bytes[2] == b'\\' || bytes[2] == b'/');
    t.starts_with('/') || t.starts_with("\\\\") || windows_drive
}

/// All settings keys, in catalogue order.
pub fn all_keys() -> impl Iterator<Item = &'static SettingSpec> {
    SETTINGS.iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f02_fr_003_every_key_has_spec_and_default_validates() {
        for &key in SettingKey::ALL {
            let spec = key.spec();
            assert_eq!(spec.key, key.key(), "spec/key mismatch for {key:?}");
            assert!(
                spec.validate(spec.default).is_ok(),
                "default for `{}` must validate",
                spec.key
            );
        }
    }

    #[test]
    fn f02_fr_003_keys_and_catalogue_match_in_both_directions() {
        // Keys → catalogue: every SettingKey has exactly one matching spec.
        for &key in SettingKey::ALL {
            let matches: Vec<&SettingSpec> =
                SETTINGS.iter().filter(|s| s.key == key.key()).collect();
            assert_eq!(
                matches.len(),
                1,
                "key {} has {} catalogue entries",
                key.key(),
                matches.len()
            );
        }
        // Catalogue → keys: every catalogue entry is a known key.
        for spec in SETTINGS {
            assert!(
                SettingKey::ALL.iter().any(|&k| k.key() == spec.key),
                "catalogue entry `{}` is not a SettingKey",
                spec.key
            );
        }
        // No duplicates in either list.
        let mut keys: Vec<&str> = SETTINGS.iter().map(|s| s.key).collect();
        keys.sort_unstable();
        keys.dedup();
        assert_eq!(keys.len(), SETTINGS.len(), "catalogue has duplicate keys");
        assert_eq!(
            SettingKey::ALL.len(),
            SETTINGS.len(),
            "key/catalogue count mismatch"
        );
    }

    #[test]
    fn f02_fr_003_option_lists_match_f02_section_4() {
        // credit.limit_policy is NONE/WARN/BLOCK (never ALLOW).
        assert_eq!(
            SettingKey::CreditLimitPolicy.spec().options,
            ENUM_NONE_WARN_BLOCK
        );
        assert!(
            SettingKey::CreditLimitPolicy
                .spec()
                .options
                .contains(&"NONE")
        );
        assert!(
            !SettingKey::CreditLimitPolicy
                .spec()
                .options
                .contains(&"ALLOW")
        );
        // stock.negative_policy remains ALLOW/WARN/BLOCK.
        assert_eq!(
            SettingKey::StockNegativePolicy.spec().options,
            ENUM_ALLOW_WARN_BLOCK
        );
        // Defaults validate and match F02 §4 defaults.
        assert_eq!(
            SettingKey::CreditLimitPolicy.spec().default,
            SettingValue::Str("WARN")
        );
        assert_eq!(
            SettingKey::StockNegativePolicy.spec().default,
            SettingValue::Str("WARN")
        );
    }

    #[test]
    fn f02_ac_003_price_code_key_is_owner_only() {
        assert!(SettingKey::LabelsPriceCodeKey.is_owner_only());
        assert!(!SettingKey::SalesCopiesCash.is_owner_only());
        assert!(!SettingKey::StockNegativePolicy.is_owner_only());
    }

    #[test]
    fn f02_fr_008_module_switches_are_on_by_default() {
        for (key, name) in [
            (SettingKey::ModulesVehicles, "modules.vehicles"),
            (SettingKey::ModulesMechanics, "modules.mechanics"),
            (SettingKey::ModulesInsurance, "modules.insurance"),
        ] {
            let spec = key.spec();
            assert_eq!(SettingKey::from_key(name), Some(key));
            assert_eq!(spec.ty, SettingType::Bool);
            assert_eq!(spec.default, SettingValue::Bool(true));
            assert!(!spec.owner_only);
        }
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
        // Credit limit rejects the obsolete ALLOW option.
        let credit = SettingKey::CreditLimitPolicy.spec();
        assert!(credit.validate(SettingValue::Str("ALLOW")).is_err());
        assert!(credit.validate(SettingValue::Str("NONE")).is_ok());
        assert!(credit.validate(SettingValue::Str("WARN")).is_ok());
        assert!(credit.validate(SettingValue::Str("BLOCK")).is_ok());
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

    #[test]
    fn f20_fr_004_backup_auto_time_validates_hh_mm() {
        let spec = SettingKey::BackupAutoTime.spec();
        assert_eq!(spec.ty, SettingType::Time);
        assert!(spec.validate(SettingValue::Str("00:00")).is_ok());
        assert!(spec.validate(SettingValue::Str("13:00")).is_ok());
        assert!(spec.validate(SettingValue::Str("23:59")).is_ok());
        assert_eq!(
            spec.validate(SettingValue::Str("24:00")),
            Err(SettingsError::InvalidTime {
                key: "backup.auto_time"
            })
        );
        assert_eq!(
            spec.validate(SettingValue::Str("13:60")),
            Err(SettingsError::InvalidTime {
                key: "backup.auto_time"
            })
        );
        assert_eq!(
            spec.validate(SettingValue::Str("1300")),
            Err(SettingsError::InvalidTime {
                key: "backup.auto_time"
            })
        );
        assert_eq!(
            spec.validate(SettingValue::Str("13:0")),
            Err(SettingsError::InvalidTime {
                key: "backup.auto_time"
            })
        );
        assert_eq!(
            spec.validate(SettingValue::Str("1:00")),
            Err(SettingsError::InvalidTime {
                key: "backup.auto_time"
            })
        );
    }
}
