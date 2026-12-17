//! F16-FR-023 automatic reversal of a general journal entry on a chosen date: scheduling at
//! post, settlement on the date (idempotent), cancellation by a manual reversal, a closed
//! period that blocks until re-opened, and the period-close hook.
//!
//! Money is integer cents: 400.00 is `40_000`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use rusqlite::params;
use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    Empty, GlJournalPostRequest, GlJournalReverseRequest, JournalEntry, JournalLineInput,
    PeriodCloseRequest, PeriodReopenRequest, PeriodsSetupRequest,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp, assert_integrity};

const AMOUNT: i64 = 40_000;

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn setup() -> (TestApp, Ctx) {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.app
        .periods_setup(
            &owner,
            PeriodsSetupRequest {
                client_request_id: "fy-2026".into(),
                start_year: 2026,
            },
        )
        .unwrap();
    (t, owner)
}

fn account_id(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_accounts WHERE code = ?1",
            params![code],
            |r| r.get(0),
        )
    })
}

fn line(account: i64, debit: i64, credit: i64) -> JournalLineInput {
    JournalLineInput {
        account_id: account,
        debit,
        credit,
        description: None,
        party_type: None,
        party_id: None,
    }
}

/// A balanced journal (Dr accrued expense, Cr accrued liability) dated `date`, reversing
/// on `reversal` when given.
fn post(
    t: &TestApp,
    owner: &Ctx,
    request: &str,
    date: &str,
    reversal: Option<&str>,
) -> sl_app::AppResult<JournalEntry> {
    t.app.gl_journal_post(
        owner,
        GlJournalPostRequest {
            client_request_id: request.into(),
            business_date: date.into(),
            narration: "Accrued electricity".into(),
            lines: vec![
                line(account_id(t, "6200"), AMOUNT, 0),
                line(account_id(t, "2400"), 0, AMOUNT),
            ],
            reversal_date: reversal.map(str::to_string),
        },
    )
}

fn status_of(t: &TestApp, entry_id: i64) -> String {
    t.sql(|c| {
        c.query_row(
            "SELECT status FROM journal_entries WHERE id = ?1",
            params![entry_id],
            |r| r.get(0),
        )
    })
}

fn count_where(t: &TestApp, sql: &str) -> i64 {
    t.sql(|c| c.query_row(sql, [], |r| r.get(0)))
}

fn period_id_for(t: &TestApp, date: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT id FROM gl_periods WHERE start_date <= ?1 AND end_date >= ?1",
            params![date],
            |r| r.get(0),
        )
    })
}

#[test]
fn f16_fr_023_automatic_reversal_posts_a_reversing_entry_on_its_date() {
    let (t, owner) = setup();
    let je = post(&t, &owner, "jv-auto", "2026-12-10", Some("2026-12-31")).unwrap();
    let sched = je.scheduled_reversal.clone().expect("a scheduled reversal");
    assert_eq!(sched.reversal_date, "2026-12-31");
    assert_eq!(sched.status, "PENDING");

    // Not yet due: nothing is reversed.
    let early = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!(early.reversed, 0);
    assert_eq!(status_of(&t, je.id), "POSTED");

    // On the date: the reversing entry is dated that day and the original is marked.
    t.clock.set("2026-12-31T04:30:00Z");
    let owner = t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    let run = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!((run.reversed, run.blocked, run.cancelled), (1, 0, 0));
    assert_eq!(status_of(&t, je.id), "REVERSED");
    let (date, reversal_of): (String, i64) = t.sql(|c| {
        c.query_row(
            "SELECT business_date, reversal_of_id FROM journal_entries
             WHERE reversal_of_id = ?1",
            params![je.id],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!((date.as_str(), reversal_of), ("2026-12-31", je.id));
    assert_integrity(&t.db).unwrap();

    // Settled once: a second run reverses nothing more (idempotent).
    let again = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!(again.reversed, 0);
    assert_eq!(
        count_where(
            &t,
            "SELECT COUNT(*) FROM journal_entries WHERE reversal_of_id IS NOT NULL"
        ),
        1
    );
    let settled = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!(settled.reversed, 0);
    assert_eq!(
        count_where(
            &t,
            "SELECT COUNT(*) FROM journal_scheduled_reversals WHERE status = 'DONE'"
        ),
        1
    );
    assert_eq!(
        count_where(
            &t,
            "SELECT COUNT(*) FROM audit_log WHERE action = 'gl_journal.auto_reversed'"
        ),
        1
    );
}

#[test]
fn f16_fr_023_reversal_date_must_follow_the_journal_date() {
    let (t, owner) = setup();
    let same_day = post(&t, &owner, "jv-same", "2026-12-10", Some("2026-12-10"));
    assert_eq!(code_of(same_day), ErrorCode::Validation);
    let before = post(&t, &owner, "jv-before", "2026-12-10", Some("2026-12-01"));
    assert_eq!(code_of(before), ErrorCode::Validation);
    // Nothing was written by the refused attempts.
    assert_eq!(
        count_where(&t, "SELECT COUNT(*) FROM journal_scheduled_reversals"),
        0
    );
    assert_eq!(count_where(&t, "SELECT COUNT(*) FROM journal_entries"), 0);
}

#[test]
fn f16_fr_023_a_manual_reversal_cancels_the_scheduled_one() {
    let (t, owner) = setup();
    let je = post(&t, &owner, "jv-manual", "2026-12-10", Some("2026-12-31")).unwrap();
    t.app
        .gl_journal_reverse(
            &owner,
            GlJournalReverseRequest {
                entry_id: je.id,
                reason: "Entered in error".into(),
                business_date: None,
            },
        )
        .unwrap();
    let row: String = t.sql(|c| {
        c.query_row(
            "SELECT status FROM journal_scheduled_reversals WHERE entry_id = ?1",
            params![je.id],
            |r| r.get(0),
        )
    });
    assert_eq!(row, "CANCELLED");

    // On the date nothing is reversed a second time.
    t.clock.set("2026-12-31T04:30:00Z");
    let owner = t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    let run = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!(run.reversed, 0);
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_023_a_closed_period_blocks_the_reversal_until_it_is_reopened() {
    let (t, owner) = setup();
    let je = post(&t, &owner, "jv-closed", "2026-12-10", Some("2026-12-20")).unwrap();
    let december = period_id_for(&t, "2026-12-10");
    t.app
        .periods_close(
            &owner,
            PeriodCloseRequest {
                period_id: december,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();

    // The date arrives while the period is closed: left PENDING and counted as blocked.
    t.clock.set("2026-12-20T04:30:00Z");
    let owner = t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    let blocked = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!((blocked.reversed, blocked.blocked), (0, 1));
    assert_eq!(status_of(&t, je.id), "POSTED");

    // Re-opened: the next run reverses it.
    t.app
        .periods_reopen(
            &owner,
            PeriodReopenRequest {
                period_id: december,
                reason: "Late bill".into(),
            },
        )
        .unwrap();
    let run = t.app.gl_journal_reversals_run(&owner, Empty {}).unwrap();
    assert_eq!((run.reversed, run.blocked), (1, 0));
    assert_eq!(status_of(&t, je.id), "REVERSED");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_023_period_close_settles_reversals_due_by_today_first() {
    let (t, owner) = setup();
    // Dated 1 Dec, reversing 5 Dec; today is 15 Dec (the fixed clock), so it is due.
    let je = post(&t, &owner, "jv-due", "2026-12-01", Some("2026-12-05")).unwrap();
    let december = period_id_for(&t, "2026-12-01");
    t.app
        .periods_close(
            &owner,
            PeriodCloseRequest {
                period_id: december,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    assert_eq!(status_of(&t, je.id), "REVERSED");
    let reversal_date: String = t.sql(|c| {
        c.query_row(
            "SELECT business_date FROM journal_entries WHERE reversal_of_id = ?1",
            params![je.id],
            |r| r.get(0),
        )
    });
    assert_eq!(reversal_date, "2026-12-05");
    assert_integrity(&t.db).unwrap();
}

#[test]
fn f16_fr_023_scheduled_reversal_is_shown_on_the_entry_until_it_settles() {
    let (t, owner) = setup();
    let je = post(&t, &owner, "jv-show", "2026-12-10", Some("2026-12-31")).unwrap();
    let got = t
        .app
        .gl_journal_post(
            &owner,
            GlJournalPostRequest {
                client_request_id: "jv-show".into(),
                business_date: "2026-12-10".into(),
                narration: "Accrued electricity".into(),
                lines: vec![
                    line(account_id(&t, "6200"), AMOUNT, 0),
                    line(account_id(&t, "2400"), 0, AMOUNT),
                ],
                reversal_date: Some("2026-12-31".into()),
            },
        )
        .unwrap();
    // The same request id replays the original entry, not a second one.
    assert_eq!(got.id, je.id);
    assert_eq!(count_where(&t, "SELECT COUNT(*) FROM journal_entries"), 1);
    let sched = got.scheduled_reversal.expect("a schedule");
    assert_eq!(
        (sched.status.as_str(), sched.reversal_entry_id),
        ("PENDING", None)
    );
}
