//! F21 audit trail at service level.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_contract::ErrorCode;
use sl_contract::dto::{AuditFilter, AuditSearchRequest, Empty};
use sl_testkit::{OWNER_CODE, TestApp};

#[test]
fn f21_fr_003_audit_chain_verifies_and_detects_tamper() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let _ = t.login("CASH1", "wrong-one");
    let _ = t.login("CASH1", "1111");

    let report = t.app.audit_verify_chain(&owner, Empty {}).unwrap();
    assert!(report.ok);
    assert!(report.rows_checked >= 4);
    assert_eq!(report.first_bad_id, None);

    // A direct UPDATE is blocked by the trigger (F21-AC-002) …
    let blocked = t.db.write(|c| {
        c.execute("UPDATE audit_log SET summary = 'x' WHERE id = 2", [])
            .map_err(sl_infra_sqlite::Error::from)
    });
    assert!(blocked.is_err());
    // … and an edit made around it with an external tool is detected.
    t.sql(|c| {
        c.execute_batch(
            "DROP TRIGGER audit_log_no_update;
             UPDATE audit_log SET summary = 'nothing happened' WHERE id = 2;",
        )
    });
    let report = t.app.audit_verify_chain(&owner, Empty {}).unwrap();
    assert!(!report.ok);
    assert_eq!(report.first_bad_id, Some(2));
}

#[test]
fn f21_fr_004_search_filters_by_user_action_and_date() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    t.clock.advance_minutes(24 * 60);
    let _ = t.login("CASH1", "1111");
    // The first session idled out over night; log in again.
    let owner = t.login(OWNER_CODE, sl_testkit::OWNER_PASSWORD).unwrap();
    let search = |filter: AuditFilter| {
        t.app
            .audit_search(
                &owner,
                AuditSearchRequest {
                    filter,
                    limit: Some(50),
                    offset: None,
                },
            )
            .unwrap()
    };

    let by_user = search(AuditFilter {
        user_code: Some("cash1".into()),
        ..Default::default()
    });
    assert_eq!(by_user.total, 1);
    assert_eq!(by_user.rows[0].action, "auth.login");

    let created = search(AuditFilter {
        action: Some("user.".into()),
        ..Default::default()
    });
    assert_eq!(created.total, 1);
    assert_eq!(created.rows[0].user_code, OWNER_CODE);

    // Dates are Colombo business days.
    let day1 = search(AuditFilter {
        from: Some("2026-12-15".into()),
        to: Some("2026-12-15".into()),
        ..Default::default()
    });
    let day2 = search(AuditFilter {
        from: Some("2026-12-16".into()),
        ..Default::default()
    });
    assert_eq!(day2.total, 2, "two logins on the second day");
    assert_eq!(
        day1.total + day2.total,
        search(AuditFilter::default()).total
    );

    let text = search(AuditFilter {
        query: Some("CASH1".into()),
        ..Default::default()
    });
    assert!(text.total >= 2);

    let bad = t.app.audit_search(
        &owner,
        AuditSearchRequest {
            filter: AuditFilter {
                from: Some("15/12/2026".into()),
                ..Default::default()
            },
            limit: None,
            offset: None,
        },
    );
    assert_eq!(bad.unwrap_err().code, ErrorCode::Validation);
}
