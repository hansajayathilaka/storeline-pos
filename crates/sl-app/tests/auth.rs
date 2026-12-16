//! F01 authentication at service level (in-memory DB, fixed clock).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_app::ports::Tx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    ApproveRequest, AuditFilter, AuditSearchRequest, ChangeSecretRequest, Empty, LoginRequest,
    RecoverOwnerRequest, SetupOwnerRequest,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, OWNER_PIN, TestApp};

const PRICE_BELOW_COST: &str = "sales.invoice.price_below_cost";

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn audit_actions(t: &TestApp, owner: &Ctx, prefix: &str) -> Vec<String> {
    t.app
        .audit_search(
            owner,
            AuditSearchRequest {
                filter: AuditFilter {
                    action: Some(prefix.into()),
                    ..AuditFilter::default()
                },
                limit: Some(500),
                offset: None,
            },
        )
        .unwrap()
        .rows
        .into_iter()
        .map(|r| r.action)
        .collect()
}

#[test]
fn f01_ac_001_empty_db_reports_setup_required() {
    let t = TestApp::new();
    let status = t.app.app_status(&Ctx::anonymous(), Empty {}).unwrap();
    assert!(status.setup_required);
    assert_eq!(status.app_version, "test");
    assert!(status.schema_version >= 15);

    // Nothing else is reachable: no session, and no user can log in.
    assert_eq!(
        code_of(t.app.users_list(&Ctx::anonymous(), Default::default())),
        ErrorCode::AuthRequired
    );
    assert_eq!(
        code_of(t.login("SYSTEM", "anything")),
        ErrorCode::AuthInvalid
    );

    let (owner, res) = t.setup_owner();
    assert!(!res.recovery_code.is_empty());
    assert_eq!(res.session.user.roles, ["OWNER"]);
    assert!(!t.app.app_status(&owner, Empty {}).unwrap().setup_required);

    // Set-up runs once.
    let again = t.app.auth_setup_owner(
        &Ctx::anonymous(),
        SetupOwnerRequest {
            code: "OTHER".into(),
            full_name: "Other".into(),
            password: "secret-1".into(),
            pin: "4321".into(),
        },
    );
    assert_eq!(code_of(again), ErrorCode::Conflict);
}

#[test]
fn f01_br_002_setup_validates_code_password_and_pin() {
    let t = TestApp::new();
    let req = |code: &str, password: &str, pin: &str| SetupOwnerRequest {
        code: code.into(),
        full_name: "Owner".into(),
        password: password.into(),
        pin: pin.into(),
    };
    for bad in [
        req("A", "secret-1", "4321"),
        req("OWNER 1", "secret-1", "4321"),
        req("OWNER1", "short", "4321"),
        req("OWNER1", "secret-1", "12"),
        req("1234", "secret-1", "1234"),
    ] {
        let err = t.app.auth_setup_owner(&Ctx::anonymous(), bad).unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation, "{err}");
    }
    assert!(
        t.app
            .app_status(&Ctx::anonymous(), Empty {})
            .unwrap()
            .setup_required
    );
}

#[test]
fn f01_fr_002_login_with_password_or_pin() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");

    let s = t
        .app
        .auth_login(
            &Ctx::anonymous(),
            LoginRequest {
                user_code: "cash1".into(),
                secret: "1111".into(),
            },
        )
        .unwrap();
    assert_eq!(s.user.code, "CASH1");
    assert!(s.permissions.contains(&"sales.invoice.create".to_string()));
    assert_eq!(s.business_date, "2026-12-15");
    assert_eq!(s.idle_minutes, 15);
    assert!(t.login("CASH1", "cash1-pass").is_ok());
    assert_eq!(code_of(t.login("CASH1", "2222")), ErrorCode::AuthInvalid);
}

#[test]
fn f01_ac_003_lockout_5_minutes() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");

    for _ in 0..4 {
        assert_eq!(
            code_of(t.login("CASH1", "wrong-pass")),
            ErrorCode::AuthInvalid
        );
    }
    // The 5th failure locks the account.
    let err = t.login("CASH1", "wrong-pass").unwrap_err();
    assert_eq!(err.code, ErrorCode::AuthLocked);
    assert!(err.details.unwrap()["locked_until"].is_string());

    // The correct password is refused for 5 minutes.
    assert_eq!(
        code_of(t.login("CASH1", "cash1-pass")),
        ErrorCode::AuthLocked
    );
    t.clock.advance_minutes(4);
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthLocked);
    t.clock.advance_minutes(1);
    assert!(t.login("CASH1", "cash1-pass").is_ok());

    let actions = audit_actions(&t, &owner, "auth.");
    assert_eq!(
        actions.iter().filter(|a| *a == "auth.login_failed").count(),
        5
    );
    assert_eq!(actions.iter().filter(|a| *a == "auth.locked").count(), 1);
}

#[test]
fn sec_003_owner_unlocks_account() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let id = t.create_user(&owner, "CASH1", "CASHIER", "1111");
    for _ in 0..5 {
        let _ = t.login("CASH1", "nope-nope");
    }
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthLocked);
    let user = t
        .app
        .users_unlock(&owner, sl_contract::dto::UserIdRequest { id })
        .unwrap();
    assert_eq!(user.locked_until, None);
    assert!(t.login("CASH1", "1111").is_ok());
}

#[test]
fn f01_ac_005_secrets_stored_as_argon2id() {
    let t = TestApp::new();
    let (owner, res) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let approval = t
        .app
        .auth_approve(
            &cashier,
            ApproveRequest {
                action: PRICE_BELOW_COST.into(),
                approver_code: OWNER_CODE.into(),
                secret: OWNER_PIN.into(),
                reason: "Old stock".into(),
                entity_type: None,
                entity_id: None,
            },
        )
        .unwrap();

    let users: Vec<(String, Option<String>)> = t.sql(|c| {
        let mut s = c.prepare("SELECT password_hash, pin_hash FROM users WHERE is_system = 0")?;
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    });
    assert_eq!(users.len(), 2);
    for (pw, pin) in &users {
        assert!(pw.starts_with("$argon2id$"), "{pw}");
        assert!(pin.as_deref().unwrap().starts_with("$argon2id$"));
        for plain in [OWNER_PASSWORD, OWNER_PIN, "cash1-pass", "1111"] {
            assert!(!pw.contains(plain));
        }
    }

    let recovery: String = t.sql(|c| {
        c.query_row(
            "SELECT CAST(code_hash AS TEXT) FROM owner_recovery",
            [],
            |r| r.get(0),
        )
    });
    assert!(recovery.starts_with("$argon2id$"));
    assert!(!recovery.contains(&res.recovery_code));

    let token = owner.token.clone().unwrap();
    let session_hash: Vec<u8> =
        t.sql(|c| c.query_row("SELECT token_hash FROM sessions LIMIT 1", [], |r| r.get(0)));
    assert_eq!(session_hash.len(), 32);
    assert_ne!(session_hash, token.as_bytes());
    let approval_hash: Vec<u8> =
        t.sql(|c| c.query_row("SELECT token_hash FROM approvals", [], |r| r.get(0)));
    assert_ne!(approval_hash, approval.approval_token.as_bytes());

    // No audit row carries a secret.
    let audit: String = t.sql(|c| {
        c.query_row(
            "SELECT group_concat(COALESCE(summary,'') || COALESCE(diff_json,''), '|') FROM audit_log",
            [],
            |r| r.get(0),
        )
    });
    for plain in [OWNER_PASSWORD, OWNER_PIN, "cash1-pass", "1111"] {
        assert!(!audit.contains(plain), "{plain} in audit");
    }
}

#[test]
fn f01_fr_007_approval_token_single_use_2_minutes() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    t.create_user(&owner, "CASH2", "CASHIER", "2222");
    let cashier = t.login("CASH1", "1111").unwrap();
    let approve = |reason: &str, approver: &str, secret: &str| {
        t.app.auth_approve(
            &cashier,
            ApproveRequest {
                action: PRICE_BELOW_COST.into(),
                approver_code: approver.into(),
                secret: secret.into(),
                reason: reason.into(),
                entity_type: None,
                entity_id: None,
            },
        )
    };

    // A cashier cannot approve; a reason is required; a wrong PIN is refused.
    assert_eq!(
        code_of(approve("Old stock", "CASH2", "2222")),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(approve("  ", OWNER_CODE, OWNER_PIN)),
        ErrorCode::Validation
    );
    assert_eq!(
        code_of(approve("Old stock", OWNER_CODE, "0000")),
        ErrorCode::AuthInvalid
    );

    let ok = approve("Old stock", OWNER_CODE, OWNER_PIN).unwrap();
    assert_eq!(ok.approver_name, "Shop Owner");
    assert_eq!(ok.expires_at, "2026-12-15T04:32:00.000Z");

    let cashier_id = t.app.auth_session(&cashier, Empty {}).unwrap().user.id;
    let consume_as = |token: &str, action: &str, user: i64| {
        t.app.write(|tx: &dyn Tx| {
            t.app
                .approval_consume(tx, token, action, user, Some(("sales_invoice", 7)))
        })
    };
    let consume = |token: &str, action: &str| consume_as(token, action, cashier_id);
    // Wrong action: refused, and the token stays usable.
    assert_eq!(
        code_of(consume(&ok.approval_token, "sales.invoice.void")),
        ErrorCode::ApprovalRequired
    );
    // Another user cannot spend the requester's token either.
    assert_eq!(
        code_of(consume_as(
            &ok.approval_token,
            PRICE_BELOW_COST,
            cashier_id + 1
        )),
        ErrorCode::ApprovalRequired
    );
    let grant = consume(&ok.approval_token, PRICE_BELOW_COST).unwrap();
    assert!(grant.approver_id > 1);
    // Single use.
    assert_eq!(
        code_of(consume(&ok.approval_token, PRICE_BELOW_COST)),
        ErrorCode::ApprovalRequired
    );

    // Valid for 2 minutes only.
    let late = approve("Damaged box", OWNER_CODE, OWNER_PIN).unwrap();
    t.clock.advance_minutes(2);
    assert_eq!(
        code_of(consume(&late.approval_token, PRICE_BELOW_COST)),
        ErrorCode::ApprovalRequired
    );

    // The approver and reason are in the audit trail.
    let rows: Vec<(Option<i64>, Option<String>)> = t.sql(|c| {
        let mut s =
            c.prepare("SELECT approver_id, summary FROM audit_log WHERE action = 'auth.approved'")?;
        s.query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?.collect()
    });
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].0, Some(grant.approver_id));
    assert_eq!(rows[0].1.as_deref(), Some("Old stock"));
    let source: (String, i64) = t.sql(|c| {
        c.query_row(
            "SELECT used_source_type, used_source_id FROM approvals WHERE used_at IS NOT NULL",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(source, ("sales_invoice".to_string(), 7));
}

#[test]
fn f01_fr_010_recovery_issues_new_code() {
    let t = TestApp::new();
    let (_, setup) = t.setup_owner();
    let first = setup.recovery_code.clone();
    assert_eq!(first.len(), 19, "{first}");

    let recover = |code: &str, password: &str| {
        t.app.auth_recover_owner(
            &Ctx::anonymous(),
            RecoverOwnerRequest {
                user_code: OWNER_CODE.into(),
                recovery_code: code.into(),
                new_password: password.into(),
            },
        )
    };
    assert_eq!(
        code_of(recover("AAAA-BBBB-CCCC-DDDD", "new-pass-1")),
        ErrorCode::AuthInvalid
    );

    // Typed in lower case without hyphens still matches.
    let typed = first.replace('-', "").to_lowercase();
    let second = recover(&typed, "new-pass-1").unwrap().recovery_code;
    assert_ne!(second, first);

    assert_eq!(
        code_of(t.login(OWNER_CODE, OWNER_PASSWORD)),
        ErrorCode::AuthInvalid
    );
    assert!(t.login(OWNER_CODE, "new-pass-1").is_ok());

    // The used code is spent; the new one works once.
    assert_eq!(
        code_of(recover(&first, "new-pass-2")),
        ErrorCode::AuthInvalid
    );
    assert!(recover(&second, "new-pass-3").is_ok());
    assert!(t.login(OWNER_CODE, "new-pass-3").is_ok());
}

#[test]
fn sec_005_idle_timeout_ends_session() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();

    // Cashier: 15 minutes of no activity.
    t.clock.advance_minutes(14);
    assert!(t.app.auth_session(&cashier, Empty {}).is_ok());
    t.clock.advance_minutes(14);
    assert!(
        t.app.auth_session(&cashier, Empty {}).is_ok(),
        "activity resets the timer"
    );
    t.clock.advance_minutes(15);
    let err = t.app.auth_session(&cashier, Empty {}).unwrap_err();
    assert_eq!(err.code, ErrorCode::AuthRequired);
    assert_eq!(err.details.unwrap()["reason"], "IDLE");
    // Ended for good; re-login with the PIN works.
    assert_eq!(
        code_of(t.app.auth_session(&cashier, Empty {})),
        ErrorCode::AuthRequired
    );
    assert!(t.login("CASH1", "1111").is_ok());

    let reason: String = t.sql(|c| {
        c.query_row(
            "SELECT s.end_reason FROM sessions s JOIN users u ON u.id = s.user_id
             WHERE u.code = 'CASH1' AND s.ended_at IS NOT NULL",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reason, "IDLE");

    // Every other role: 60 minutes.
    let owner2 = t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    t.clock.advance_minutes(59);
    assert!(t.app.auth_session(&owner2, Empty {}).is_ok());
    t.clock.advance_minutes(60);
    assert_eq!(
        code_of(t.app.auth_session(&owner2, Empty {})),
        ErrorCode::AuthRequired
    );
}

#[test]
fn sec_005_logout_ends_session() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.app.auth_logout(&owner, Empty {}).unwrap();
    assert_eq!(
        code_of(t.app.auth_session(&owner, Empty {})),
        ErrorCode::AuthRequired
    );
    let reason: String =
        t.sql(|c| c.query_row("SELECT end_reason FROM sessions", [], |r| r.get(0)));
    assert_eq!(reason, "LOGOUT");
}

#[test]
fn f01_fr_006_quick_switch_ends_previous_session() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();

    // A failed switch keeps the current session.
    let bad = t.app.auth_switch_user(
        &cashier,
        LoginRequest {
            user_code: OWNER_CODE.into(),
            secret: "0000".into(),
        },
    );
    assert_eq!(code_of(bad), ErrorCode::AuthInvalid);
    assert!(t.app.auth_session(&cashier, Empty {}).is_ok());

    let s = t
        .app
        .auth_switch_user(
            &cashier,
            LoginRequest {
                user_code: OWNER_CODE.into(),
                secret: OWNER_PIN.into(),
            },
        )
        .unwrap();
    assert_eq!(s.user.code, OWNER_CODE);
    assert_eq!(
        code_of(t.app.auth_session(&cashier, Empty {})),
        ErrorCode::AuthRequired
    );
    let reasons: Vec<String> = t.sql(|c| {
        let mut st = c.prepare("SELECT end_reason FROM sessions WHERE ended_at IS NOT NULL")?;
        st.query_map([], |r| r.get(0))?.collect()
    });
    assert_eq!(reasons, ["SWITCH"]);
}

#[test]
fn f01_fr_005_change_own_secret() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let change = |current: &str, pw: Option<&str>, pin: Option<&str>| {
        t.app.auth_change_secret(
            &cashier,
            ChangeSecretRequest {
                current_password: current.into(),
                new_password: pw.map(str::to_string),
                new_pin: pin.map(str::to_string),
            },
        )
    };
    assert_eq!(
        code_of(change("wrong-one", Some("new-pass-1"), None)),
        ErrorCode::AuthInvalid
    );
    assert_eq!(
        code_of(change("cash1-pass", None, Some("12"))),
        ErrorCode::Validation
    );
    change("cash1-pass", Some("new-pass-1"), Some("5555")).unwrap();
    assert!(t.login("CASH1", "new-pass-1").is_ok());
    assert!(t.login("CASH1", "5555").is_ok());
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthInvalid);
}

#[test]
fn d6_restart_ends_open_sessions() {
    let t = TestApp::new();
    let (_owner, _) = t.setup_owner();
    // A second App on the same database = an app restart.
    let store = std::sync::Arc::new(sl_infra_sqlite::SqliteStore::from_shared(t.db.clone()));
    let _restarted = sl_app::App::new(sl_app::AppDeps {
        store: store.clone(),
        clock: t.clock.clone(),
        ids: std::sync::Arc::new(sl_testkit::SeqIds::default()),
        hasher: std::sync::Arc::new(sl_infra_sqlite::Argon2Hasher),
        renderer: std::sync::Arc::new(sl_infra_print::PrintRenderer),
        print_sink: t.sink.clone(),
        backups: store.clone(),
        maintenance: store,
        backups_dir: t.backups_dir(),
        logs_dir: None,
        app_version: "test".into(),
    })
    .unwrap();
    let reason: String =
        t.sql(|c| c.query_row("SELECT end_reason FROM sessions", [], |r| r.get(0)));
    assert_eq!(reason, "RESTART");
}

#[test]
fn f01_fr_007_cannot_approve_own_request() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let refused = t.app.auth_approve(
        &owner,
        ApproveRequest {
            action: PRICE_BELOW_COST.into(),
            approver_code: OWNER_CODE.into(),
            secret: OWNER_PIN.into(),
            reason: "Mine".into(),
            entity_type: None,
            entity_id: None,
        },
    );
    assert_eq!(code_of(refused), ErrorCode::Forbidden);
}

#[test]
fn f01_fr_007_bound_approval_refused_for_another_entity() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let cashier_id = t.app.auth_session(&cashier, Empty {}).unwrap().user.id;
    let ok = t
        .app
        .auth_approve(
            &cashier,
            ApproveRequest {
                action: PRICE_BELOW_COST.into(),
                approver_code: OWNER_CODE.into(),
                secret: OWNER_PIN.into(),
                reason: "Bound".into(),
                entity_type: Some("item".into()),
                entity_id: Some(5),
            },
        )
        .unwrap();
    let consume = |source: Option<(&str, i64)>| {
        t.app.write(|tx: &dyn Tx| {
            t.app
                .approval_consume(tx, &ok.approval_token, PRICE_BELOW_COST, cashier_id, source)
        })
    };
    assert_eq!(
        code_of(consume(Some(("item", 6)))),
        ErrorCode::ApprovalRequired
    );
    assert_eq!(
        code_of(consume(Some(("grn", 5)))),
        ErrorCode::ApprovalRequired
    );
    assert_eq!(code_of(consume(None)), ErrorCode::ApprovalRequired);
    assert!(consume(Some(("item", 5))).is_ok());
}

#[test]
fn sec_003_parallel_wrong_attempts_cannot_bypass_lockout() {
    // A file database, as in production: the in-memory one returns SQLITE_LOCKED to a
    // reader that meets the writer, which the busy timeout does not retry (flaky).
    let t = TestApp::on_disk();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");

    // 24 simultaneous guesses: only 5 may be counted, the rest meet the lock.
    let codes: Vec<ErrorCode> = std::thread::scope(|s| {
        let handles: Vec<_> = (0..24)
            .map(|_| s.spawn(|| t.login("CASH1", "wrong-pass").unwrap_err().code))
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    assert!(
        codes
            .iter()
            .all(|c| matches!(c, ErrorCode::AuthInvalid | ErrorCode::AuthLocked)),
        "{codes:?}"
    );
    let failed: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'auth.login_failed'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(failed, 5, "exactly five attempts are counted");
    let locks: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM audit_log WHERE action = 'auth.locked'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(locks, 1);
    // The correct secret is refused while locked.
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthLocked);
}

#[test]
fn sec_003_wrong_current_password_counts_towards_lockout() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let change = |current: &str| {
        t.app.auth_change_secret(
            &cashier,
            ChangeSecretRequest {
                current_password: current.into(),
                new_password: Some("brand-new-pass".into()),
                new_pin: None,
            },
        )
    };
    for _ in 0..4 {
        assert_eq!(code_of(change("nope-nope")), ErrorCode::AuthInvalid);
    }
    assert_eq!(code_of(change("nope-nope")), ErrorCode::AuthLocked);
    // Locked: even the right current password is refused, and login too.
    assert_eq!(code_of(change("cash1-pass")), ErrorCode::AuthLocked);
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthLocked);
}

#[test]
fn f01_fr_010_recovery_ends_existing_owner_sessions() {
    let t = TestApp::new();
    let (owner, setup) = t.setup_owner();
    assert!(t.app.auth_session(&owner, Empty {}).is_ok());
    t.app
        .auth_recover_owner(
            &Ctx::anonymous(),
            RecoverOwnerRequest {
                user_code: OWNER_CODE.into(),
                recovery_code: setup.recovery_code,
                new_password: "new-pass-1".into(),
            },
        )
        .unwrap();
    assert_eq!(
        code_of(t.app.auth_session(&owner, Empty {})),
        ErrorCode::AuthRequired
    );
}

#[test]
fn sec_003_unknown_user_gets_same_error_as_wrong_secret() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    assert_eq!(
        code_of(t.login("NOBODY", "whatever")),
        ErrorCode::AuthInvalid
    );
    assert_eq!(
        code_of(t.login("CASH1", "whatever")),
        ErrorCode::AuthInvalid
    );
}

fn stored_failures(t: &TestApp, code: &str) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT failed_attempts FROM users WHERE code = ?1",
            [code],
            |r| r.get(0),
        )
    })
}

/// SEC-003: a correct approval or secret change clears earlier wrong attempts,
/// as a login does, so later mistypes do not lock the supervisor out.
#[test]
fn sec_003_successful_approval_and_secret_change_reset_failures() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let approve = |secret: &str, id: &str| {
        t.app.auth_approve(
            &cashier,
            ApproveRequest {
                action: PRICE_BELOW_COST.into(),
                approver_code: OWNER_CODE.into(),
                secret: secret.into(),
                reason: id.into(),
                entity_type: None,
                entity_id: None,
            },
        )
    };

    for i in 0..4 {
        assert_eq!(
            code_of(approve("wrong-secret", &format!("wrong {i}"))),
            ErrorCode::AuthInvalid
        );
    }
    assert_eq!(stored_failures(&t, OWNER_CODE), 4);
    approve(OWNER_PIN, "Old stock").expect("correct approval");
    assert_eq!(stored_failures(&t, OWNER_CODE), 0, "approval resets");

    // Four more mistypes do not lock: the count started again at zero.
    for _ in 0..4 {
        assert_eq!(
            code_of(approve("wrong-secret", "again")),
            ErrorCode::AuthInvalid
        );
    }
    assert_eq!(stored_failures(&t, OWNER_CODE), 4);

    // A correct secret change resets the count too.
    let change = |current: &str| {
        t.app.auth_change_secret(
            &owner,
            ChangeSecretRequest {
                current_password: current.into(),
                new_password: Some(OWNER_PASSWORD.into()),
                new_pin: None,
            },
        )
    };
    // Four failures are on record; a fifth would lock, so the change must be correct.
    change(OWNER_PASSWORD).expect("correct change");
    assert_eq!(stored_failures(&t, OWNER_CODE), 0, "secret change resets");
}
