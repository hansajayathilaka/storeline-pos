//! F20-FR-003 backup rotation: which automatic backups stay on disk.
//!
//! A pure rule with no I/O. A snapshot is one automatic backup that is still on disk,
//! with the Colombo calendar day it was taken. The rule keeps:
//!
//! - **daily:** the newest snapshot of each of the last `daily` calendar days (today
//!   is the first);
//! - **weekly:** the newest snapshot of each of the last `weekly` Monday-start weeks that
//!   lie entirely before the daily window;
//! - **monthly:** the newest snapshot of each of the last `monthly` calendar months
//!   (the current month is the first);
//! - the newest snapshot overall, so rotation can never leave the shop with no backup.
//!
//! Every other snapshot is pruned. Tiers overlap: a snapshot kept by one tier is kept
//! once.

use crate::date::DateYmd;
use std::collections::{BTreeMap, BTreeSet};

/// How many backups each tier keeps (settings `backup.keep_daily`, `…_weekly`,
/// `…_monthly`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RetentionPolicy {
    pub daily: u32,
    pub weekly: u32,
    pub monthly: u32,
}

/// One automatic backup on disk: its run id (higher is newer) and the Colombo day it
/// was taken.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Snapshot {
    pub id: i64,
    pub day: DateYmd,
}

/// The newest snapshot per key (`id` decides which is newer).
fn newest_per<K: Ord>(
    snapshots: impl Iterator<Item = Snapshot>,
    key: impl Fn(&Snapshot) -> K,
) -> BTreeMap<K, Snapshot> {
    let mut newest: BTreeMap<K, Snapshot> = BTreeMap::new();
    for s in snapshots {
        newest
            .entry(key(&s))
            .and_modify(|cur| {
                if s.id > cur.id {
                    *cur = s;
                }
            })
            .or_insert(s);
    }
    newest
}

/// The run ids to keep under `policy`, as seen on `today` (Colombo).
#[must_use]
pub fn keep_ids(snapshots: &[Snapshot], today: DateYmd, policy: RetentionPolicy) -> BTreeSet<i64> {
    let mut keep = BTreeSet::new();
    if let Some(newest) = snapshots.iter().max_by_key(|s| s.id) {
        keep.insert(newest.id);
    }

    // Age in days: 0 is today. The daily window is ages 0..daily.
    let age = |s: &Snapshot| today.days_since(s.day);
    let daily = i64::from(policy.daily);

    // Daily: the newest snapshot of each day inside the window.
    for s in newest_per(
        snapshots
            .iter()
            .copied()
            .filter(|s| age(s) >= 0 && age(s) < daily),
        |s| s.day,
    )
    .values()
    {
        keep.insert(s.id);
    }

    // Weekly: the newest snapshot of each of the last `weekly` weeks that lie entirely
    // before the daily window (a week that straddles the window edge is not counted).
    let older = snapshots.iter().copied().filter(|s| age(s) >= daily);
    let weeks = newest_per(older, |s| s.day.week_start());
    for s in weeks.values().rev().take(policy.weekly as usize) {
        keep.insert(s.id);
    }

    // Monthly: the newest snapshot of each of the last `monthly` calendar months.
    let month_index = |d: DateYmd| {
        let (y, m) = d.month_key();
        i64::from(y) * 12 + i64::from(m) - 1
    };
    let today_index = month_index(today);
    let monthly = i64::from(policy.monthly);
    let months = newest_per(
        snapshots.iter().copied().filter(|s| {
            month_index(s.day) <= today_index && today_index - month_index(s.day) < monthly
        }),
        |s| month_index(s.day),
    );
    for s in months.values() {
        keep.insert(s.id);
    }
    keep
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(y: i32, m: u8, d: u8) -> DateYmd {
        DateYmd::from_ymd(y, m, d).unwrap()
    }

    /// One automatic backup per day for `days` days ending on `last`, ids ascending.
    fn daily_history(last: DateYmd, days: i64) -> Vec<Snapshot> {
        // Oldest first, so the newest snapshot is last.
        (0..days)
            .rev()
            .map(|n| Snapshot {
                id: days - n,
                day: last.add_days(-n).unwrap(),
            })
            .collect()
    }

    const POLICY: RetentionPolicy = RetentionPolicy {
        daily: 7,
        weekly: 4,
        monthly: 12,
    };

    #[test]
    fn f20_fr_003_after_40_days_of_daily_backups_7_daily_4_weekly_and_1_monthly_remain() {
        // 2026-12-10 is a Thursday. History: one backup a day, 2026-11-01 … 2026-12-10.
        let today = day(2026, 12, 10);
        let snaps = daily_history(today, 40);
        let keep = keep_ids(&snaps, today, POLICY);
        let kept_days: BTreeSet<DateYmd> = snaps
            .iter()
            .filter(|s| keep.contains(&s.id))
            .map(|s| s.day)
            .collect();
        let expected: BTreeSet<DateYmd> = [
            // daily: 2026-12-04 … 2026-12-10
            day(2026, 12, 4),
            day(2026, 12, 5),
            day(2026, 12, 6),
            day(2026, 12, 7),
            day(2026, 12, 8),
            day(2026, 12, 9),
            day(2026, 12, 10),
            // weekly: newest of the weeks of 11-30 (Dec 3), 11-23, 11-16, 11-09
            day(2026, 12, 3),
            day(2026, 11, 29),
            day(2026, 11, 22),
            day(2026, 11, 15),
            // monthly: newest of November (Dec 3 is December's older snapshot in the
            // week of 11-30, so November's newest, 11-30, is the one monthly adds)
            day(2026, 11, 30),
        ]
        .into_iter()
        .collect();
        assert_eq!(kept_days, expected);
        assert_eq!(keep.len(), 12, "7 daily + 4 weekly + 1 monthly out of 40");
    }

    #[test]
    fn f20_fr_003_rotation_never_removes_the_newest_backup() {
        let today = day(2026, 12, 10);
        // A single backup from months ago, with a tiny policy.
        let snaps = vec![Snapshot {
            id: 1,
            day: day(2026, 3, 1),
        }];
        let keep = keep_ids(
            &snaps,
            today,
            RetentionPolicy {
                daily: 1,
                weekly: 0,
                monthly: 0,
            },
        );
        assert_eq!(keep, BTreeSet::from([1]));
    }

    #[test]
    fn f20_fr_003_newest_snapshot_of_a_day_wins() {
        let today = day(2026, 12, 10);
        let snaps = vec![
            Snapshot { id: 5, day: today },
            Snapshot { id: 9, day: today },
            Snapshot { id: 7, day: today },
        ];
        let keep = keep_ids(
            &snaps,
            today,
            RetentionPolicy {
                daily: 1,
                weekly: 0,
                monthly: 0,
            },
        );
        assert_eq!(keep, BTreeSet::from([9]));
    }

    #[test]
    fn f20_fr_003_zero_tiers_keep_only_the_newest() {
        let today = day(2026, 12, 10);
        let snaps = daily_history(today, 10);
        let keep = keep_ids(
            &snaps,
            today,
            RetentionPolicy {
                daily: 0,
                weekly: 0,
                monthly: 0,
            },
        );
        assert_eq!(keep, BTreeSet::from([snaps.last().unwrap().id]));
    }

    #[test]
    fn f20_fr_003_monthly_window_is_twelve_months() {
        let today = day(2026, 12, 20);
        // One backup on the 15th of each of the 14 months up to December 2026.
        let snaps: Vec<Snapshot> = (0..14)
            .map(|n| {
                let index = 2026 * 12 + 11 - n; // December 2026 minus n months
                let year = index / 12;
                let month = u8::try_from(index % 12 + 1).unwrap();
                Snapshot {
                    id: 100 - i64::from(n),
                    day: day(year, month, 15),
                }
            })
            .collect();
        let keep = keep_ids(
            &snaps,
            today,
            RetentionPolicy {
                daily: 0,
                weekly: 0,
                monthly: 12,
            },
        );
        // The last 12 calendar months are kept (December 2026 back to January 2026);
        // the two older snapshots (November and December 2025) are pruned.
        assert_eq!(keep.len(), 12);
        assert!(!keep.contains(&snaps[12].id));
        assert!(!keep.contains(&snaps[13].id));
        assert!(keep.contains(&snaps[11].id));
    }
}
