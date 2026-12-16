//! F16 general ledger rules: account codes and types, the balance rule, the
//! fiscal calendar and the posting-key catalogue. Pure: no I/O, no serde.
//!
//! Money is [`Money`] (integer cents). A journal line carries exactly one side:
//! a debit or a credit, never both and never neither (F16 §8).

use crate::date::DateYmd;
use crate::money::Money;
use thiserror::Error;

/// Rule-level failures. The application maps each to a field error or a
/// `CONFLICT` with a reason.
#[derive(Debug, Clone, PartialEq, Eq, Error)]
pub enum GlError {
    #[error("account code must be 4 to 6 digits")]
    InvalidCode,
    #[error("name must be 1 to 80 characters")]
    InvalidName,
    #[error("sub-type is not valid for this account type")]
    InvalidSubType,
    #[error("a control account takes system postings only")]
    ControlAccount,
    #[error("the account is inactive")]
    InactiveAccount,
    #[error("manual postings are not allowed on this account")]
    ManualNotAllowed,
    #[error("an entry needs at least two lines")]
    TooFewLines,
    #[error("each line needs exactly one amount, a debit or a credit, above zero")]
    InvalidLine,
    #[error("debits ({debit} cents) do not equal credits ({credit} cents)")]
    Unbalanced { debit: i64, credit: i64 },
    #[error("amount is too large")]
    Overflow,
    #[error("period start month must be 1 to 12")]
    InvalidStartMonth,
}

/// The five account types (F16 §3).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum AccountType {
    Asset,
    Liability,
    Equity,
    Income,
    Expense,
}

impl AccountType {
    pub const ALL: [Self; 5] = [
        Self::Asset,
        Self::Liability,
        Self::Equity,
        Self::Income,
        Self::Expense,
    ];

    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|t| t.as_str() == s)
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Asset => "ASSET",
            Self::Liability => "LIABILITY",
            Self::Equity => "EQUITY",
            Self::Income => "INCOME",
            Self::Expense => "EXPENSE",
        }
    }

    /// Assets and expenses grow on the debit side; the rest on the credit side.
    #[must_use]
    pub const fn debit_normal(self) -> bool {
        matches!(self, Self::Asset | Self::Expense)
    }

    /// Sub-types allowed for this type (the statement layout, F16 §4).
    #[must_use]
    pub const fn sub_types(self) -> &'static [&'static str] {
        match self {
            Self::Asset => &[
                "CASH",
                "BANK",
                "RECEIVABLE",
                "INVENTORY",
                "CURRENT_ASSET",
                "FIXED_ASSET",
                "CONTRA_ASSET",
            ],
            Self::Liability => &[
                "PAYABLE",
                "TAX",
                "COMMISSION",
                "CUSTOMER_ADVANCE",
                "OTHER_LIABILITY",
            ],
            Self::Equity => &["CAPITAL", "DRAWINGS", "RETAINED", "OPENING"],
            Self::Income => &["REVENUE", "OTHER_INCOME"],
            Self::Expense => &["COST_OF_SALES", "OPERATING_EXPENSE"],
        }
    }
}

/// Control account kinds (F16 §3). A control account takes system postings only.
pub const CONTROL_KINDS: &[&str] = &["AR", "AP", "INVENTORY", "COMMISSION", "TAX"];

#[must_use]
pub fn is_control_kind(s: &str) -> bool {
    CONTROL_KINDS.contains(&s)
}

/// F16-FR-001: a code is 4 to 6 ASCII digits.
pub fn validate_code(code: &str) -> Result<String, GlError> {
    let c = code.trim();
    if (4..=6).contains(&c.len()) && c.bytes().all(|b| b.is_ascii_digit()) {
        Ok(c.to_string())
    } else {
        Err(GlError::InvalidCode)
    }
}

pub fn validate_name(name: &str) -> Result<String, GlError> {
    let n = name.trim();
    if (1..=80).contains(&n.chars().count()) {
        Ok(n.to_string())
    } else {
        Err(GlError::InvalidName)
    }
}

/// The sub-type must belong to the account's type.
pub fn validate_sub_type(account_type: AccountType, sub_type: &str) -> Result<(), GlError> {
    if account_type.sub_types().contains(&sub_type) {
        Ok(())
    } else {
        Err(GlError::InvalidSubType)
    }
}

/// Flags that decide whether an account takes a manual voucher or journal line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostingFlags {
    pub is_control: bool,
    pub allow_manual: bool,
    pub is_active: bool,
}

/// F16-BR-002: control accounts are refused on manual vouchers and journals.
/// Inactive accounts and accounts without manual posting are refused too.
pub fn manual_line_allowed(flags: PostingFlags) -> Result<(), GlError> {
    if flags.is_control {
        Err(GlError::ControlAccount)
    } else if !flags.is_active {
        Err(GlError::InactiveAccount)
    } else if !flags.allow_manual {
        Err(GlError::ManualNotAllowed)
    } else {
        Ok(())
    }
}

/// One side-carrying amount of a journal line.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Amounts {
    pub debit: Money,
    pub credit: Money,
}

impl Amounts {
    #[must_use]
    pub const fn debit(cents: Money) -> Self {
        Self {
            debit: cents,
            credit: Money::ZERO,
        }
    }

    #[must_use]
    pub const fn credit(cents: Money) -> Self {
        Self {
            debit: Money::ZERO,
            credit: cents,
        }
    }
}

/// A line has exactly one side above zero (F16 §8 check).
pub fn validate_line(a: Amounts) -> Result<(), GlError> {
    let d = a.debit.cents();
    let c = a.credit.cents();
    if d < 0 || c < 0 || (d > 0) == (c > 0) {
        Err(GlError::InvalidLine)
    } else {
        Ok(())
    }
}

/// F16-BR-001: every line is valid, there are at least two, and Σ debit = Σ
/// credit. Returns the total on each side.
pub fn check_balanced(lines: &[Amounts]) -> Result<Money, GlError> {
    if lines.len() < 2 {
        return Err(GlError::TooFewLines);
    }
    let mut debit: i64 = 0;
    let mut credit: i64 = 0;
    for line in lines {
        validate_line(*line)?;
        debit = debit
            .checked_add(line.debit.cents())
            .ok_or(GlError::Overflow)?;
        credit = credit
            .checked_add(line.credit.cents())
            .ok_or(GlError::Overflow)?;
    }
    if debit != credit {
        return Err(GlError::Unbalanced { debit, credit });
    }
    Ok(Money(debit))
}

/// Net balance in cents: debit minus credit (positive = debit balance).
#[must_use]
pub fn net(debit: i64, credit: i64) -> Option<i64> {
    debit.checked_sub(credit)
}

/// Days in a month of a Gregorian year.
#[must_use]
pub fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        2 if is_leap(year) => 29,
        2 => 28,
        4 | 6 | 9 | 11 => 30,
        _ => 31,
    }
}

const fn is_leap(year: i32) -> bool {
    (year % 4 == 0 && year % 100 != 0) || year % 400 == 0
}

/// The calendar year in which the fiscal year that contains `date` starts
/// (F16-FR-040). With `start_month` 4 (the default), 2026-02-10 belongs to the
/// year that began on 2025-04-01.
pub fn fiscal_year_start_year(date: DateYmd, start_month: u8) -> Result<i32, GlError> {
    if !(1..=12).contains(&start_month) {
        return Err(GlError::InvalidStartMonth);
    }
    let d = date.to_time();
    let month = u8::from(d.month());
    Ok(if month >= start_month {
        d.year()
    } else {
        d.year() - 1
    })
}

/// First and last day of the fiscal year that starts in `start_year`.
pub fn fiscal_year_bounds(start_year: i32, start_month: u8) -> Result<(DateYmd, DateYmd), GlError> {
    let start =
        DateYmd::from_ymd(start_year, start_month, 1).map_err(|_| GlError::InvalidStartMonth)?;
    let next = DateYmd::from_ymd(start_year + 1, start_month, 1)
        .map_err(|_| GlError::InvalidStartMonth)?;
    let end = next.add_days(-1).ok_or(GlError::InvalidStartMonth)?;
    Ok((start, end))
}

/// Name shown for a fiscal year, e.g. `2026/27` for an April start, `2026` for
/// a January start.
#[must_use]
pub fn fiscal_year_name(start_year: i32, start_month: u8) -> String {
    if start_month == 1 {
        format!("{start_year}")
    } else {
        format!("{start_year}/{:02}", (start_year + 1).rem_euclid(100))
    }
}

/// The monthly period `index` (0-based) of a fiscal year: `(start, end)`.
pub fn period_bounds(
    start_year: i32,
    start_month: u8,
    index: u8,
) -> Result<(DateYmd, DateYmd), GlError> {
    let months = i32::from(start_month) - 1 + i32::from(index);
    let year = start_year + months.div_euclid(12);
    let month = u8::try_from(months.rem_euclid(12) + 1).map_err(|_| GlError::InvalidStartMonth)?;
    let start = DateYmd::from_ymd(year, month, 1).map_err(|_| GlError::InvalidStartMonth)?;
    let end = DateYmd::from_ymd(year, month, days_in_month(year, month))
        .map_err(|_| GlError::InvalidStartMonth)?;
    Ok((start, end))
}

/// The 1-based period number (1 = first month of the fiscal year) of a date.
pub fn period_no_for(date: DateYmd, start_month: u8) -> Result<u8, GlError> {
    if !(1..=12).contains(&start_month) {
        return Err(GlError::InvalidStartMonth);
    }
    let month = u8::from(date.to_time().month());
    Ok((month + 12 - start_month) % 12 + 1)
}

/// How a posting key is used: which account type it must map to, and whether
/// the default posting map leaves it unmapped (it depends on a bank account).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PostingKeySpec {
    pub key: &'static str,
    pub expected: AccountType,
    pub bank_linked: bool,
    /// The control kind the mapped account must have, for a key that posts to a
    /// control sub-ledger (F16-FR-002). `None` when any account of the type will do.
    pub control: Option<&'static str>,
}

/// Every event key the posting engine uses (F16-FR-002). A key may also carry a
/// qualifier (for example `SALE.REVENUE` with a category id); the unqualified
/// mapping is the fall-back.
pub const POSTING_KEYS: &[PostingKeySpec] = &[
    PostingKeySpec {
        key: "SALE.REVENUE",
        expected: AccountType::Income,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.SERVICE",
        expected: AccountType::Income,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.RETURN",
        expected: AccountType::Income,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.COST",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.INVENTORY",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("INVENTORY"),
    },
    PostingKeySpec {
        key: "SALE.TENDER.CASH",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.TENDER.CHEQUE",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.TENDER.CARD",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.TENDER.BANK",
        expected: AccountType::Asset,
        bank_linked: true,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.TENDER.ON_ACCOUNT",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("AR"),
    },
    PostingKeySpec {
        key: "SALE.ROUNDING",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE.CASH_OVER_SHORT",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "GRN.INVENTORY",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("INVENTORY"),
    },
    PostingKeySpec {
        key: "GRN.PAYABLE",
        expected: AccountType::Liability,
        bank_linked: false,
        control: Some("AP"),
    },
    PostingKeySpec {
        key: "GRN.PPV",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "GRN.EXTRA_COST",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "GRN.CASH",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "STOCK.INVENTORY",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("INVENTORY"),
    },
    PostingKeySpec {
        key: "STOCK.COST",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "STOCK.OPENING",
        expected: AccountType::Equity,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "STOCK.ADJUST.LOSS",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "STOCK.ADJUST.GAIN",
        expected: AccountType::Income,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "COMMISSION.EXPENSE",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "COMMISSION.PAYABLE",
        expected: AccountType::Liability,
        bank_linked: false,
        control: Some("COMMISSION"),
    },
    PostingKeySpec {
        key: "RECEIPT.CASH",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "RECEIPT.CHEQUE",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "RECEIPT.BANK",
        expected: AccountType::Asset,
        bank_linked: true,
        control: None,
    },
    PostingKeySpec {
        key: "RECEIPT.AR",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("AR"),
    },
    PostingKeySpec {
        key: "RECEIPT.ADVANCE",
        expected: AccountType::Liability,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "RECEIPT.CARD",
        expected: AccountType::Asset,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "SALE_RETURN.AR",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("AR"),
    },
    PostingKeySpec {
        key: "PAYMENT.SUPPLIER",
        expected: AccountType::Liability,
        bank_linked: false,
        control: Some("AP"),
    },
    PostingKeySpec {
        key: "SUPPLIER.PAYABLE",
        expected: AccountType::Liability,
        bank_linked: false,
        control: Some("AP"),
    },
    PostingKeySpec {
        key: "CHEQUE.RETURN_AR",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("AR"),
    },
    PostingKeySpec {
        key: "CUSTOMER_NOTE.AR",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("AR"),
    },
    PostingKeySpec {
        key: "DISCOUNT.ALLOWED",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "DISCOUNT.RECEIVED",
        expected: AccountType::Income,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "BANK.CHARGES",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "BAD_DEBT",
        expected: AccountType::Expense,
        bank_linked: false,
        control: None,
    },
    PostingKeySpec {
        key: "TAX.OUTPUT",
        expected: AccountType::Liability,
        bank_linked: false,
        control: Some("TAX"),
    },
    PostingKeySpec {
        key: "TAX.INPUT",
        expected: AccountType::Asset,
        bank_linked: false,
        control: Some("TAX"),
    },
];

/// The catalogue entry of an event key.
#[must_use]
pub fn posting_key(key: &str) -> Option<&'static PostingKeySpec> {
    POSTING_KEYS.iter().find(|k| k.key == key)
}

/// Payment methods for vouchers (F16-FR-020/021).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PaymentMethod {
    Cash,
    Cheque,
    BankTransfer,
}

impl PaymentMethod {
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "CASH" => Some(Self::Cash),
            "CHEQUE" => Some(Self::Cheque),
            "BANK_TRANSFER" => Some(Self::BankTransfer),
            _ => None,
        }
    }

    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Cash => "CASH",
            Self::Cheque => "CHEQUE",
            Self::BankTransfer => "BANK_TRANSFER",
        }
    }
}

/// One account cleared by the year-end close: `net` is debit minus credit (F16-FR-042).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ClosingAccount {
    pub account_id: i64,
    pub net: i64,
}

/// The lines of the year-end closing entry. `lines` are `(account_id, debit minus
/// credit)` and are never zero; `net_profit` is positive for a profit (credit
/// balance); `drawings_moved` is the drawings balance moved to capital (debit
/// positive, zero when none).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct YearClosePlan {
    pub lines: Vec<(i64, i64)>,
    pub net_profit: i64,
    pub drawings_moved: i64,
}

/// F16-FR-042 closing entry. Every income and expense balance is cleared; the net
/// of the clearing is posted to retained earnings (a profit credits it). When
/// `drawings` is given (setting `gl.year_close.drawings_to_capital`), the drawings
/// balance is moved to capital. The lines always balance; no lines means nothing
/// to close.
pub fn year_close_plan(
    profit_and_loss: &[ClosingAccount],
    retained_earnings: i64,
    drawings: Option<ClosingAccount>,
    capital: i64,
) -> Result<YearClosePlan, GlError> {
    let mut lines = Vec::new();
    let mut total_net: i64 = 0;
    for a in profit_and_loss.iter().filter(|a| a.net != 0) {
        total_net = total_net.checked_add(a.net).ok_or(GlError::Overflow)?;
        lines.push((a.account_id, -a.net));
    }
    if total_net != 0 {
        lines.push((retained_earnings, total_net));
    }
    let mut drawings_moved = 0;
    if let Some(d) = drawings.filter(|d| d.net != 0) {
        drawings_moved = d.net;
        lines.push((d.account_id, -d.net));
        lines.push((capital, d.net));
    }
    let debit_minus_credit: i64 = lines
        .iter()
        .try_fold(0i64, |acc, (_, v)| acc.checked_add(*v))
        .ok_or(GlError::Overflow)?;
    if debit_minus_credit != 0 {
        return Err(GlError::Unbalanced {
            debit: debit_minus_credit.max(0),
            credit: (-debit_minus_credit).max(0),
        });
    }
    Ok(YearClosePlan {
        lines,
        net_profit: -total_net,
        drawings_moved,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> DateYmd {
        DateYmd::parse(s).unwrap()
    }

    fn lines(pairs: &[(i64, i64)]) -> Vec<Amounts> {
        pairs
            .iter()
            .map(|&(dr, cr)| Amounts {
                debit: Money(dr),
                credit: Money(cr),
            })
            .collect()
    }

    #[test]
    fn f16_fr_001_code_must_be_4_to_6_digits() {
        assert_eq!(validate_code("1000").unwrap(), "1000");
        assert_eq!(validate_code(" 123456 ").unwrap(), "123456");
        assert_eq!(validate_code("123"), Err(GlError::InvalidCode));
        assert_eq!(validate_code("1234567"), Err(GlError::InvalidCode));
        assert_eq!(validate_code("12A4"), Err(GlError::InvalidCode));
        assert_eq!(validate_code(""), Err(GlError::InvalidCode));
    }

    #[test]
    fn f16_fr_001_sub_type_must_belong_to_type() {
        assert!(validate_sub_type(AccountType::Asset, "BANK").is_ok());
        assert_eq!(
            validate_sub_type(AccountType::Asset, "REVENUE"),
            Err(GlError::InvalidSubType)
        );
        assert_eq!(AccountType::parse("EXPENSE"), Some(AccountType::Expense));
        assert_eq!(AccountType::parse("expense"), None);
    }

    #[test]
    fn f16_br_001_entry_must_balance() {
        let ok = check_balanced(&lines(&[(25_000, 0), (0, 25_000)])).unwrap();
        assert_eq!(ok, Money(25_000));
        assert_eq!(
            check_balanced(&lines(&[(25_000, 0), (0, 24_999)])),
            Err(GlError::Unbalanced {
                debit: 25_000,
                credit: 24_999
            })
        );
    }

    #[test]
    fn f16_br_001_lines_need_one_side_and_two_lines() {
        assert_eq!(
            check_balanced(&lines(&[(100, 100), (0, 0)])),
            Err(GlError::InvalidLine)
        );
        assert_eq!(
            check_balanced(&lines(&[(0, 0), (0, 0)])),
            Err(GlError::InvalidLine)
        );
        assert_eq!(
            check_balanced(&lines(&[(-5, 0), (0, -5)])),
            Err(GlError::InvalidLine)
        );
        assert_eq!(
            check_balanced(&lines(&[(100, 0)])),
            Err(GlError::TooFewLines)
        );
    }

    #[test]
    fn f16_br_002_control_account_refused_for_manual_lines() {
        let control = PostingFlags {
            is_control: true,
            allow_manual: false,
            is_active: true,
        };
        assert_eq!(manual_line_allowed(control), Err(GlError::ControlAccount));
        let no_manual = PostingFlags {
            is_control: false,
            allow_manual: false,
            is_active: true,
        };
        assert_eq!(
            manual_line_allowed(no_manual),
            Err(GlError::ManualNotAllowed)
        );
        let ok = PostingFlags {
            is_control: false,
            allow_manual: true,
            is_active: true,
        };
        assert!(manual_line_allowed(ok).is_ok());
    }

    #[test]
    fn f16_fr_042_closing_moves_profit_to_retained_earnings_and_clears_income_and_expense() {
        // Income 1000 (credit), expense 400 (debit): profit 600 to retained earnings.
        let plan = year_close_plan(
            &[
                ClosingAccount {
                    account_id: 40,
                    net: -1000,
                },
                ClosingAccount {
                    account_id: 50,
                    net: 400,
                },
            ],
            3200,
            None,
            3000,
        )
        .unwrap();
        assert_eq!(plan.net_profit, 600);
        assert_eq!(plan.drawings_moved, 0);
        assert!(plan.lines.contains(&(40, 1000)));
        assert!(plan.lines.contains(&(50, -400)));
        assert!(plan.lines.contains(&(3200, -600)));
        let sum: i64 = plan.lines.iter().map(|(_, v)| v).sum();
        assert_eq!(sum, 0);
    }

    #[test]
    fn f16_fr_042_a_loss_debits_retained_earnings() {
        let plan = year_close_plan(
            &[
                ClosingAccount {
                    account_id: 40,
                    net: -100,
                },
                ClosingAccount {
                    account_id: 50,
                    net: 250,
                },
            ],
            3200,
            None,
            3000,
        )
        .unwrap();
        assert_eq!(plan.net_profit, -150);
        assert!(plan.lines.contains(&(3200, 150)));
    }

    #[test]
    fn f16_fr_042_drawings_move_to_capital_when_configured() {
        let plan = year_close_plan(
            &[ClosingAccount {
                account_id: 40,
                net: -500,
            }],
            3200,
            Some(ClosingAccount {
                account_id: 3100,
                net: 120,
            }),
            3000,
        )
        .unwrap();
        assert_eq!(plan.drawings_moved, 120);
        assert!(plan.lines.contains(&(3100, -120)));
        assert!(plan.lines.contains(&(3000, 120)));
        let sum: i64 = plan.lines.iter().map(|(_, v)| v).sum();
        assert_eq!(sum, 0);
    }

    #[test]
    fn f16_fr_042_nothing_to_close_gives_no_lines() {
        let plan = year_close_plan(
            &[ClosingAccount {
                account_id: 40,
                net: 0,
            }],
            3200,
            None,
            3000,
        )
        .unwrap();
        assert!(plan.lines.is_empty());
        assert_eq!(plan.net_profit, 0);
    }

    #[test]
    fn f16_fr_040_fiscal_year_defaults_to_april_start() {
        // 2026-12-15 is in the year that began on 1 April 2026.
        assert_eq!(fiscal_year_start_year(d("2026-12-15"), 4).unwrap(), 2026);
        // 2027-02-10 is still in the year that began on 1 April 2026.
        assert_eq!(fiscal_year_start_year(d("2027-02-10"), 4).unwrap(), 2026);
        let (start, end) = fiscal_year_bounds(2026, 4).unwrap();
        assert_eq!(start.format(), "2026-04-01");
        assert_eq!(end.format(), "2027-03-31");
        assert_eq!(fiscal_year_name(2026, 4), "2026/27");
        assert_eq!(fiscal_year_name(2026, 1), "2026");
    }

    #[test]
    fn f16_br_005_business_date_derives_period() {
        // Period 1 is April; February is period 11 of the April fiscal year.
        assert_eq!(period_no_for(d("2026-04-01"), 4).unwrap(), 1);
        assert_eq!(period_no_for(d("2027-02-10"), 4).unwrap(), 11);
        assert_eq!(period_no_for(d("2027-03-31"), 4).unwrap(), 12);
        let (start, end) = period_bounds(2026, 4, 10).unwrap();
        assert_eq!(start.format(), "2027-02-01");
        assert_eq!(end.format(), "2027-02-28");
    }

    #[test]
    fn f16_fr_040_leap_february_and_month_wrap() {
        assert_eq!(days_in_month(2028, 2), 29);
        assert_eq!(days_in_month(2100, 2), 28);
        assert_eq!(days_in_month(2000, 2), 29);
        let (start, end) = period_bounds(2027, 4, 11).unwrap();
        assert_eq!(start.format(), "2028-03-01");
        assert_eq!(end.format(), "2028-03-31");
    }

    #[test]
    fn f16_fr_002_every_posting_key_is_unique_and_typed() {
        let mut names: Vec<&str> = POSTING_KEYS.iter().map(|k| k.key).collect();
        names.sort_unstable();
        let before = names.len();
        names.dedup();
        assert_eq!(before, names.len());
        assert_eq!(
            posting_key("SALE.REVENUE").unwrap().expected,
            AccountType::Income
        );
        assert!(posting_key("SALE.TENDER.BANK").unwrap().bank_linked);
        assert!(posting_key("NOPE").is_none());
    }

    #[test]
    fn f16_fr_001_control_kinds_are_fixed() {
        for kind in ["AR", "AP", "INVENTORY", "COMMISSION", "TAX"] {
            assert!(is_control_kind(kind));
        }
        assert!(!is_control_kind("CASH"));
    }
}
