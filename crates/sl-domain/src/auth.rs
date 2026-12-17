use crate::date::Timestamp;
use std::collections::BTreeSet;
use thiserror::Error;

/// F01-BR-002 / SEC-001: password and PIN strength rules.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum SecretError {
    #[error("password must be at least 6 characters")]
    PasswordTooShort,
    #[error("PIN must be 4 to 6 digits")]
    PinInvalidLength,
    #[error("PIN must be digits only")]
    PinNotNumeric,
    #[error("PIN must not be the same as the user code")]
    PinEqualsUserCode,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Error)]
pub enum OwnerError {
    #[error("at least one active Owner must always remain")]
    LastOwner,
}

/// Password/PIN policy (F01-BR-002).
pub struct SecretPolicy;

impl SecretPolicy {
    /// Password: at least 6 characters (SEC-001).
    pub fn validate_password(password: &str) -> Result<(), SecretError> {
        if password.chars().count() < 6 {
            return Err(SecretError::PasswordTooShort);
        }
        Ok(())
    }

    /// PIN: 4–6 digits, and not equal to the user code (F01-BR-002).
    pub fn validate_pin(pin: &str, user_code: &str) -> Result<(), SecretError> {
        let len = pin.chars().count();
        if !(4..=6).contains(&len) {
            return Err(SecretError::PinInvalidLength);
        }
        if !pin.chars().all(|c| c.is_ascii_digit()) {
            return Err(SecretError::PinNotNumeric);
        }
        if pin == user_code {
            return Err(SecretError::PinEqualsUserCode);
        }
        Ok(())
    }
}

/// SEC-003: after 5 failed attempts the account locks for 5 minutes.
pub struct LockoutPolicy;

impl LockoutPolicy {
    pub const MAX_FAILED_ATTEMPTS: u32 = 5;
    pub const LOCK_MINUTES: i64 = 5;

    /// Record one failure. Returns `(new_failed_count, locked_until_if_just_locked)`.
    pub fn record_failure(now: Timestamp, failed_attempts: u32) -> (u32, Option<Timestamp>) {
        let next = failed_attempts.saturating_add(1);
        if next >= Self::MAX_FAILED_ATTEMPTS {
            (next, Some(now.plus_minutes(Self::LOCK_MINUTES)))
        } else {
            (next, None)
        }
    }

    /// Whether the account is currently locked.
    pub fn is_locked(locked_until: Option<Timestamp>, now: Timestamp) -> bool {
        locked_until.is_some_and(|until| now < until)
    }

    /// A successful login resets the failure counter.
    pub fn reset_failures() -> u32 {
        0
    }

    /// SEC-003: once the lock has expired the failure counter starts over. Returns
    /// the effective failed-attempt count for the next attempt: 0 if a lock has
    /// lapsed, otherwise the stored count (failures before the first lock keep
    /// counting towards it).
    pub fn effective_failed_attempts(
        now: Timestamp,
        failed_attempts: u32,
        locked_until: Option<Timestamp>,
    ) -> u32 {
        match locked_until {
            Some(until) if now >= until => 0,
            _ => failed_attempts,
        }
    }
}

/// Owner-only concrete permissions (users-and-roles §2, Owner column only).
/// A wildcard never matches these: they must be granted by name, so an
/// `items.*` grant cannot approve a last-cost change (F01-BR-004).
pub const OWNER_ONLY_PERMISSIONS: &[&str] = &[
    "items.last_cost.approve",
    "stock.opening.approve",
    "gl.year.close",
    "gl.accounts.manage",
    "gl.period.reopen",
    "backup.restore",
    "masters.import",
    "maintenance.run",
    "audit.view",
];

/// Wildcards that are Owner-only as a whole (users-and-roles §2). A custom role
/// may not hold them.
pub const OWNER_ONLY_WILDCARDS: &[&str] = &["settings.*", "users.*", "roles.*"];

/// Whether granting the wildcard `wildcard` (`area.*`) would hand out an
/// Owner-only right: the wildcard is itself Owner-only, or its area contains an
/// Owner-only permission.
#[must_use]
pub fn wildcard_covers_owner_only(wildcard: &str) -> bool {
    let Some(prefix) = wildcard.strip_suffix('*') else {
        return false;
    };
    OWNER_ONLY_WILDCARDS.contains(&wildcard)
        || OWNER_ONLY_PERMISSIONS
            .iter()
            .any(|owner_only| owner_only.starts_with(prefix))
}

/// A set of permissions from the union of all of a user's roles (F01-BR-004).
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PermissionSet {
    permissions: BTreeSet<String>,
}

impl PermissionSet {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn insert(&mut self, permission: impl Into<String>) {
        self.permissions.insert(permission.into());
    }

    /// Exact membership (no wildcard matching). Use [`Self::allows`] for checks.
    pub fn contains(&self, permission: &str) -> bool {
        self.permissions.contains(permission)
    }

    /// Whether the set grants `required`. A grant matches when it equals
    /// `required`, or when it is a wildcard `area.*` and `required` starts with
    /// `area.` (so `settings.*` allows `settings.edit` and `settings.tax.edit`,
    /// but not `settings` itself). Wildcards are stored as written and only
    /// matched here; they are never expanded when roles are seeded.
    pub fn allows(&self, required: &str) -> bool {
        if self.permissions.contains(required) {
            return true;
        }
        if OWNER_ONLY_PERMISSIONS.contains(&required) {
            return false;
        }
        self.permissions.iter().any(|granted| {
            granted
                .strip_suffix('*')
                .is_some_and(|prefix| prefix.ends_with('.') && required.starts_with(prefix))
        })
    }

    pub fn len(&self) -> usize {
        self.permissions.len()
    }

    pub fn is_empty(&self) -> bool {
        self.permissions.is_empty()
    }

    pub fn iter(&self) -> impl Iterator<Item = &str> {
        self.permissions.iter().map(String::as_str)
    }

    /// Union of permissions across several roles; duplicates collapse (F01-BR-004).
    pub fn union(roles: impl IntoIterator<Item = impl IntoIterator<Item = String>>) -> Self {
        let mut set = Self::new();
        for role in roles {
            for permission in role {
                set.insert(permission);
            }
        }
        set
    }
}

/// F01-BR-003: at least one active user must always hold the Owner role.
pub struct OwnerGuard;

impl OwnerGuard {
    /// `active_owner_count` is the number of active users holding the Owner role
    /// before the change; `target_is_active_owner` marks whether the affected user
    /// currently holds Owner (and would lose it / be deactivated).
    pub fn ensure_not_last_owner(
        target_is_active_owner: bool,
        active_owner_count: usize,
    ) -> Result<(), OwnerError> {
        if target_is_active_owner && active_owner_count <= 1 {
            Err(OwnerError::LastOwner)
        } else {
            Ok(())
        }
    }
}

/// SEC-005: default idle timeout in minutes — Cashier 15, every other role 60.
pub fn default_idle_minutes(role_code: &str) -> i64 {
    if role_code.eq_ignore_ascii_case("CASHIER") {
        15
    } else {
        60
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn f01_br_002_pin_4_to_6_digits_not_user_code() {
        assert_eq!(
            SecretPolicy::validate_password("12345"),
            Err(SecretError::PasswordTooShort)
        );
        assert_eq!(SecretPolicy::validate_password("123456"), Ok(()));

        assert_eq!(
            SecretPolicy::validate_pin("123", "CASHIER"),
            Err(SecretError::PinInvalidLength)
        );
        assert_eq!(
            SecretPolicy::validate_pin("1234567", "CASHIER"),
            Err(SecretError::PinInvalidLength)
        );
        assert_eq!(
            SecretPolicy::validate_pin("12ab", "CASHIER"),
            Err(SecretError::PinNotNumeric)
        );
        assert_eq!(
            SecretPolicy::validate_pin("1234", "1234"),
            Err(SecretError::PinEqualsUserCode)
        );
        assert_eq!(SecretPolicy::validate_pin("1234", "CASHIER"), Ok(()));
    }

    #[test]
    fn f01_ac_003_locked_after_5_failures_for_5_minutes() {
        let start = Timestamp::from_iso8601("2026-12-14T10:00:00Z").unwrap();
        let (count, locked_until) = LockoutPolicy::record_failure(start, 4);
        assert_eq!(count, 5);
        let locked_until = locked_until.unwrap();

        // Locked immediately after the 5th failure.
        assert!(LockoutPolicy::is_locked(Some(locked_until), start));
        // Still locked at 4 minutes.
        assert!(LockoutPolicy::is_locked(
            Some(locked_until),
            start.plus_minutes(4)
        ));
        // Unlocked after 5 minutes have elapsed.
        assert!(!LockoutPolicy::is_locked(
            Some(locked_until),
            start.plus_minutes(5)
        ));
        assert!(!LockoutPolicy::is_locked(
            Some(locked_until),
            start.plus_minutes(6)
        ));
        // No lock before the threshold.
        assert!(!LockoutPolicy::is_locked(None, start));
    }

    #[test]
    fn f01_ac_003_lockout_resets_counter_after_expiry() {
        let start = Timestamp::from_iso8601("2026-12-14T10:00:00Z").unwrap();
        let (count, locked_until) = LockoutPolicy::record_failure(start, 4);
        assert_eq!(count, 5);
        let locked_until = locked_until.unwrap();

        // While locked, the stored counter is preserved.
        assert_eq!(
            LockoutPolicy::effective_failed_attempts(start, 5, Some(locked_until)),
            5
        );
        // Once the lock lapses, the counter resets to zero.
        let after = start.plus_minutes(5);
        assert_eq!(
            LockoutPolicy::effective_failed_attempts(after, 5, Some(locked_until)),
            0
        );
        // Before any lock, earlier failures keep counting.
        assert_eq!(LockoutPolicy::effective_failed_attempts(start, 3, None), 3);
        // A single failure after expiry does not immediately re-lock.
        let (count2, lock2) = LockoutPolicy::record_failure(after, 0);
        assert_eq!(count2, 1);
        assert_eq!(lock2, None);
    }

    #[test]
    fn f01_br_004_permissions_union() {
        let set = PermissionSet::union([
            vec![
                "sales.invoice.create".to_string(),
                "sales.reprint".to_string(),
            ],
            vec!["sales.reprint".to_string(), "items.view_cost".to_string()],
        ]);
        assert!(set.contains("sales.invoice.create"));
        assert!(set.contains("sales.reprint"));
        assert!(set.contains("items.view_cost"));
        assert_eq!(set.len(), 3);
    }

    #[test]
    fn f01_br_003_last_active_owner_cannot_be_removed() {
        assert_eq!(
            OwnerGuard::ensure_not_last_owner(true, 1),
            Err(OwnerError::LastOwner)
        );
        assert_eq!(OwnerGuard::ensure_not_last_owner(true, 2), Ok(()));
        assert_eq!(OwnerGuard::ensure_not_last_owner(false, 0), Ok(()));
        assert_eq!(OwnerGuard::ensure_not_last_owner(false, 1), Ok(()));
    }

    #[test]
    fn sec_005_idle_timeout_defaults() {
        assert_eq!(default_idle_minutes("CASHIER"), 15);
        assert_eq!(default_idle_minutes("cashier"), 15);
        assert_eq!(default_idle_minutes("OWNER"), 60);
        assert_eq!(default_idle_minutes("MANAGER"), 60);
        assert_eq!(default_idle_minutes("STOREKEEPER"), 60);
        assert_eq!(default_idle_minutes("ACCOUNTANT"), 60);
    }

    #[test]
    fn f01_br_004_wildcard_grant_matches_area_prefix_only() {
        let mut set = PermissionSet::new();
        set.insert("settings.*");
        set.insert("sales.invoice.create");
        assert!(set.allows("settings.edit"));
        assert!(set.allows("settings.tax.edit"));
        assert!(!set.allows("settings"));
        assert!(!set.allows("settingsx.edit"));
        assert!(set.allows("sales.invoice.create"));
        assert!(!set.allows("sales.invoice.void"));
        assert!(!set.contains("settings.edit"));
    }

    #[test]
    fn f01_br_004_wildcard_never_matches_owner_only_permission() {
        let mut set = PermissionSet::new();
        set.insert("items.*");
        set.insert("gl.*");
        assert!(set.allows("items.edit"));
        assert!(set.allows("items.edit_price"));
        assert!(!set.allows("items.last_cost.approve"));
        assert!(!set.allows("gl.year.close"));

        // The Owner holds the permission by name, so it still passes.
        let mut owner = PermissionSet::new();
        owner.insert("items.last_cost.approve");
        assert!(owner.allows("items.last_cost.approve"));
    }

    #[test]
    fn f01_br_004_wildcards_reaching_owner_only_are_flagged() {
        assert!(wildcard_covers_owner_only("items.*"));
        assert!(wildcard_covers_owner_only("gl.*"));
        assert!(wildcard_covers_owner_only("settings.*"));
        assert!(wildcard_covers_owner_only("users.*"));
        assert!(wildcard_covers_owner_only("roles.*"));
        assert!(!wildcard_covers_owner_only("sales.quotation.*"));
        assert!(!wildcard_covers_owner_only("reports.*"));
    }
}
