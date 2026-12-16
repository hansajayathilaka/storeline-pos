use thiserror::Error;
use time::Date;
use time::Duration;
use time::OffsetDateTime;
use time::UtcOffset;
use time::format_description::FormatItem;
use time::macros::format_description;

const YMD: &[FormatItem<'_>] = format_description!("[year]-[month]-[day]");
const TS_UTC_MILLIS: &[FormatItem<'_>] =
    format_description!("[year]-[month]-[day]T[hour]:[minute]:[second].[subsecond digits:3]Z");

/// Business date, stored and exchanged as `YYYY-MM-DD` (data-conventions §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct DateYmd(pub(crate) Date);

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum DateError {
    #[error("date must be in YYYY-MM-DD format")]
    InvalidFormat,
    #[error("business date cannot be in the future")]
    FutureBusinessDate,
    #[error("date components are out of range")]
    OutOfRange,
}

impl DateYmd {
    pub fn parse(s: &str) -> Result<Self, DateError> {
        Date::parse(s, YMD)
            .map(Self)
            .map_err(|_| DateError::InvalidFormat)
    }

    pub fn from_ymd(year: i32, month: u8, day: u8) -> Result<Self, DateError> {
        let month = time::Month::try_from(month).map_err(|_| DateError::OutOfRange)?;
        Date::from_calendar_date(year, month, day)
            .map(Self)
            .map_err(|_| DateError::OutOfRange)
    }

    pub fn from_time(date: Date) -> Self {
        Self(date)
    }

    pub fn to_time(self) -> Date {
        self.0
    }

    pub fn format(self) -> String {
        self.0
            .format(YMD)
            .unwrap_or_else(|_| unreachable!("YMD format is infallible"))
    }

    pub fn add_days(self, days: i64) -> Option<Self> {
        self.0.checked_add(Duration::days(days)).map(Self)
    }

    pub fn is_after(self, other: Self) -> bool {
        self.0 > other.0
    }

    /// Midnight at the start of this date in Asia/Colombo, as a timestamp.
    pub fn colombo_start(self) -> Timestamp {
        Timestamp(self.0.midnight().assume_offset(colombo_offset()))
    }

    /// The Monday of the week that contains this date (ISO weeks, F20 rotation).
    #[must_use]
    pub fn week_start(self) -> Self {
        let back = i64::from(self.0.weekday().number_days_from_monday());
        Self(self.0 - Duration::days(back))
    }

    /// `(year, month)`, the calendar month this date falls in (F20 rotation).
    #[must_use]
    pub fn month_key(self) -> (i32, u8) {
        (self.0.year(), u8::from(self.0.month()))
    }

    /// Whole days from `earlier` to `self` (negative when `self` is before it).
    #[must_use]
    pub fn days_since(self, earlier: Self) -> i64 {
        (self.0 - earlier.0).whole_days()
    }
}

/// UTC timestamp (ISO-8601). Displayed in Asia/Colombo (+05:30), a fixed offset
/// with no DST (tech-stack §1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct Timestamp(pub(crate) OffsetDateTime);

impl Timestamp {
    pub fn now_utc() -> Self {
        Self(OffsetDateTime::now_utc())
    }

    pub fn from_iso8601(s: &str) -> Result<Self, DateError> {
        use time::format_description::well_known::Rfc3339;
        OffsetDateTime::parse(s, &Rfc3339)
            .map(|t| Self(t.to_offset(UtcOffset::UTC)))
            .map_err(|_| DateError::InvalidFormat)
    }

    /// UTC with fixed millisecond precision: `YYYY-MM-DDTHH:MM:SS.mmmZ`. The fixed
    /// width keeps text comparison in SQL equal to time order (`expires_at`,
    /// `locked_until`), which Rfc3339's variable fraction does not.
    pub fn to_iso8601(self) -> String {
        self.0
            .to_offset(UtcOffset::UTC)
            .format(TS_UTC_MILLIS)
            .unwrap_or_else(|_| unreachable!("fixed UTC format is infallible"))
    }

    pub fn plus_minutes(self, minutes: i64) -> Self {
        Self(self.0 + Duration::minutes(minutes))
    }

    pub fn in_colombo(self) -> Self {
        Self(self.0.to_offset(colombo_offset()))
    }

    /// Asia/Colombo wall-clock time as `YYYYMMDD_HHMM`, for backup file names (F20-FR-001).
    #[must_use]
    pub fn colombo_file_stamp(self) -> String {
        let t = self.0.to_offset(colombo_offset());
        format!(
            "{:04}{:02}{:02}_{:02}{:02}",
            t.year(),
            u8::from(t.month()),
            t.day(),
            t.hour(),
            t.minute()
        )
    }

    /// The calendar date in Asia/Colombo (the default business date).
    pub fn colombo_date(self) -> DateYmd {
        DateYmd(self.0.to_offset(colombo_offset()).date())
    }

    /// Whole minutes from `earlier` to `self` (negative when `earlier` is later).
    pub fn minutes_since(self, earlier: Self) -> i64 {
        (self.0 - earlier.0).whole_minutes()
    }

    /// The calendar year in Asia/Colombo (used for yearly number-series resets).
    pub fn colombo_year(self) -> i32 {
        self.0.to_offset(colombo_offset()).year()
    }

    /// Minutes since local midnight in Asia/Colombo (0..1440), for the daily backup time.
    #[must_use]
    pub fn colombo_minute_of_day(self) -> i64 {
        let t = self.0.to_offset(colombo_offset());
        i64::from(t.hour()) * 60 + i64::from(t.minute())
    }
}

/// Sri Lanka is a fixed +05:30 offset with no daylight saving.
pub fn colombo_offset() -> UtcOffset {
    match UtcOffset::from_hms(5, 30, 0) {
        Ok(offset) => offset,
        Err(_) => unreachable!("+05:30 is always a valid offset"),
    }
}

/// data-conventions §7: business dates may not be in the future (cheque dates are
/// handled separately by the cheque feature).
pub fn check_not_future(business_date: DateYmd, today: DateYmd) -> Result<(), DateError> {
    if business_date.is_after(today) {
        Err(DateError::FutureBusinessDate)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dc7_future_business_date_refused() {
        let today = DateYmd::parse("2026-12-14").unwrap();
        let tomorrow = DateYmd::parse("2026-12-15").unwrap();
        let yesterday = DateYmd::parse("2026-12-13").unwrap();

        assert_eq!(
            check_not_future(tomorrow, today),
            Err(DateError::FutureBusinessDate)
        );
        assert_eq!(check_not_future(today, today), Ok(()));
        assert_eq!(check_not_future(yesterday, today), Ok(()));
    }

    #[test]
    fn parse_and_format_roundtrip() {
        let d = DateYmd::parse("2026-04-01").unwrap();
        assert_eq!(d.format(), "2026-04-01");
        assert_eq!(DateYmd::from_ymd(2026, 4, 1).unwrap(), d);
        assert_eq!(d.add_days(1).unwrap().format(), "2026-04-02");
        assert_eq!(d.add_days(-1).unwrap().format(), "2026-03-31");
    }

    #[test]
    fn invalid_format_rejected() {
        assert_eq!(DateYmd::parse("14-12-2026"), Err(DateError::InvalidFormat));
        assert_eq!(DateYmd::parse("not-a-date"), Err(DateError::InvalidFormat));
    }

    #[test]
    fn colombo_date_and_day_start() {
        // 20:00 UTC on the 14th is 01:30 on the 15th in Colombo.
        let t = Timestamp::from_iso8601("2026-12-14T20:00:00Z").unwrap();
        assert_eq!(t.colombo_date().format(), "2026-12-15");
        assert_eq!(t.colombo_year(), 2026);
        let start = DateYmd::parse("2026-12-15").unwrap().colombo_start();
        assert_eq!(start.to_iso8601(), "2026-12-14T18:30:00.000Z");
        assert_eq!(t.minutes_since(start), 90);
    }

    #[test]
    fn colombo_offset_is_plus_530() {
        assert_eq!(colombo_offset().whole_hours(), 5);
        assert_eq!(colombo_offset().minutes_past_hour(), 30);
    }

    #[test]
    fn timestamp_roundtrip_and_minutes() {
        let t = Timestamp::from_iso8601("2026-12-14T10:00:00Z").unwrap();
        assert_eq!(t.plus_minutes(5).to_iso8601(), "2026-12-14T10:05:00.000Z");
        // Storage text is always UTC, whatever offset the value carries.
        let local = t.in_colombo();
        assert_eq!(local.to_iso8601(), "2026-12-14T10:00:00.000Z");
        assert_eq!(local, t);
    }

    #[test]
    fn timestamp_from_iso8601_normalizes_offset_to_utc() {
        // +05:30 is normalised to UTC on parse, so equality and ISO output are
        // independent of the original offset.
        let t = Timestamp::from_iso8601("2026-12-14T10:00:00+05:30").unwrap();
        assert_eq!(t.to_iso8601(), "2026-12-14T04:30:00.000Z");
        assert_eq!(t, Timestamp::from_iso8601("2026-12-14T04:30:00Z").unwrap());
        assert_eq!(
            Timestamp::from_iso8601("2026-12-14T10:00:00+05:30").unwrap(),
            Timestamp::from_iso8601("2026-12-14T10:00:00+05:30").unwrap()
        );
    }

    #[test]
    fn dc1_timestamp_fixed_millisecond_precision_sorts_as_text() {
        let whole = Timestamp::from_iso8601("2026-12-14T10:00:00Z").unwrap();
        let half = Timestamp::from_iso8601("2026-12-14T10:00:00.5Z").unwrap();
        let colombo = Timestamp::from_iso8601("2026-12-14T15:30:00.123456+05:30").unwrap();
        assert_eq!(whole.to_iso8601(), "2026-12-14T10:00:00.000Z");
        assert_eq!(half.to_iso8601(), "2026-12-14T10:00:00.500Z");
        assert_eq!(
            colombo.in_colombo().to_iso8601(),
            "2026-12-14T10:00:00.123Z"
        );
        assert!(whole.to_iso8601() < half.to_iso8601());
        assert_eq!(Timestamp::from_iso8601(&half.to_iso8601()).unwrap(), half);
    }
}
