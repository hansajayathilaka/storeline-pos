//! F01 users/roles and F02 company, settings and number series at service level.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use serde_json::json;
use sl_app::Ctx;
use sl_app::number_series::allocate_number;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    AuditFilter, AuditSearchRequest, CompanyUpdateRequest, Empty, NumberSeriesUpdateRequest,
    RoleCodeRequest, RolesCreateRequest, RolesUpdateRequest, SettingValue, SettingsUpdateRequest,
    UserIdRequest, UsersCreateRequest, UsersUpdateRequest,
};
use sl_testkit::{OWNER_CODE, OWNER_PASSWORD, TestApp};

const PRICE_CODE_KEY: &str = "labels.price_code_key";

fn code_of<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn set(t: &TestApp, ctx: &Ctx, key: &str, value: serde_json::Value) -> sl_app::AppResult<()> {
    t.app
        .settings_update(
            ctx,
            SettingsUpdateRequest {
                values: vec![SettingValue {
                    key: key.into(),
                    value,
                }],
            },
        )
        .map(|_| ())
}

#[test]
fn f01_ac_002_cashier_settings_forbidden() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();

    assert_eq!(
        code_of(t.app.settings_get_all(&cashier, Empty {})),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(set(&t, &cashier, "sales.copies_cash", json!(2))),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(t.app.number_series_list(&cashier, Empty {})),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(t.app.company_update(
            &cashier,
            CompanyUpdateRequest {
                business_name: "X".into(),
                ..Default::default()
            }
        )),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(t.app.users_list(&cashier, Default::default())),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(t.app.roles_list(&cashier, Empty {})),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(t.app.audit_search(&cashier, Default::default())),
        ErrorCode::Forbidden
    );
    // Reading the company profile is allowed (print headers).
    assert!(t.app.company_get(&cashier, Empty {}).is_ok());
    // The Owner's wildcard `settings.*` grants the settings commands.
    assert!(t.app.settings_get_all(&owner, Empty {}).is_ok());
}

#[test]
fn f02_ac_003_cashier_cannot_read_price_code_key() {
    let t = TestApp::new();
    let (owner, setup) = t.setup_owner();
    assert!(setup.session.settings.contains_key(PRICE_CODE_KEY));

    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let session = t
        .app
        .auth_login(
            &Ctx::anonymous(),
            sl_contract::dto::LoginRequest {
                user_code: "CASH1".into(),
                secret: "1111".into(),
            },
        )
        .unwrap();
    assert!(!session.settings.contains_key(PRICE_CODE_KEY));
    assert_eq!(session.settings["sales.copies_cash"], json!(1));

    // A custom role with settings.view/edit but not settings.owner_only.
    t.app
        .roles_create(
            &owner,
            RolesCreateRequest {
                client_request_id: "role-1".into(),
                code: "SUPERVISOR".into(),
                name: "Supervisor".into(),
                permissions: vec!["settings.view".into(), "settings.edit".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    t.create_user(&owner, "SUP1", "SUPERVISOR", "3333");
    let sup = t.login("SUP1", "3333").unwrap();
    let visible = t.app.settings_get_all(&sup, Empty {}).unwrap().settings;
    assert!(visible.iter().all(|s| s.key != PRICE_CODE_KEY));
    assert!(visible.iter().any(|s| s.key == "sales.copies_cash"));
    assert_eq!(
        code_of(set(&t, &sup, PRICE_CODE_KEY, json!("QWERTYUIOP"))),
        ErrorCode::Forbidden
    );
    assert!(set(&t, &sup, "sales.copies_cash", json!(2)).is_ok());

    let all = t.app.settings_get_all(&owner, Empty {}).unwrap().settings;
    let key = all.iter().find(|s| s.key == PRICE_CODE_KEY).unwrap();
    assert!(key.owner_only);
    assert_eq!(key.value, json!("BTUSHARIDK"));
}

#[test]
fn f02_fr_006_settings_change_audited_old_new() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    set(&t, &owner, "sales.copies_cash", json!(3)).unwrap();
    set(&t, &owner, "ageing.buckets", json!([15, 30, 60])).unwrap();
    // Unchanged value: no new audit row.
    set(&t, &owner, "sales.copies_cash", json!(3)).unwrap();

    let page = t
        .app
        .audit_search(
            &owner,
            AuditSearchRequest {
                filter: AuditFilter {
                    action: Some("setting.changed".into()),
                    ..Default::default()
                },
                limit: None,
                offset: None,
            },
        )
        .unwrap();
    assert_eq!(page.total, 2);
    let copies = page
        .rows
        .iter()
        .find(|r| r.entity_code.as_deref() == Some("sales.copies_cash"))
        .unwrap();
    assert_eq!(copies.user_code, OWNER_CODE);
    let diff: serde_json::Value =
        serde_json::from_str(copies.diff_json.as_deref().unwrap()).unwrap();
    assert_eq!(diff, json!({ "sales.copies_cash": [1, 3] }));

    // Invalid values are refused and nothing is saved (all-or-nothing).
    let err = t
        .app
        .settings_update(
            &owner,
            SettingsUpdateRequest {
                values: vec![
                    SettingValue {
                        key: "sales.copies_credit".into(),
                        value: json!(4),
                    },
                    SettingValue {
                        key: "stock.negative_policy".into(),
                        value: json!("SOMETIMES"),
                    },
                    SettingValue {
                        key: "no.such.key".into(),
                        value: json!(1),
                    },
                ],
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
    assert_eq!(err.details.unwrap()["errors"].as_array().unwrap().len(), 2);
    let all = t.app.settings_get_all(&owner, Empty {}).unwrap().settings;
    let credit = all.iter().find(|s| s.key == "sales.copies_credit").unwrap();
    assert_eq!(credit.value, json!(2));
    let copies = all.iter().find(|s| s.key == "sales.copies_cash").unwrap();
    assert_eq!(
        (copies.value.clone(), copies.default.clone()),
        (json!(3), json!(1))
    );
}

#[test]
fn f02_ac_002_series_below_last_used_refused() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    for n in 1..=5 {
        let no = t.app.write(|tx| allocate_number(tx, "INV", 2026)).unwrap();
        assert_eq!(no, format!("INV-{n:06}"));
    }
    let list = t.app.number_series_list(&owner, Empty {}).unwrap().series;
    let inv = list.iter().find(|s| s.doc_type == "INV").unwrap();
    assert_eq!((inv.next_number, inv.last_used), (6, 5));
    assert_eq!(inv.preview, "INV-000006");

    let update = |next: i64| {
        t.app.number_series_update(
            &owner,
            NumberSeriesUpdateRequest {
                doc_type: "INV".into(),
                prefix: "INV-".into(),
                next_number: next,
                padding: 6,
                yearly_reset: false,
                row_version: None,
            },
        )
    };
    for below in [3, 5] {
        let err = update(below).unwrap_err();
        assert_eq!(err.code, ErrorCode::Validation);
        assert_eq!(err.details.unwrap()["errors"][0]["field"], "next_number");
    }
    let raised = update(100).unwrap();
    assert_eq!(
        (raised.next_number, raised.preview.as_str()),
        (100, "INV-000100")
    );

    // A yearly series embeds the year.
    let yearly = t
        .app
        .number_series_update(
            &owner,
            NumberSeriesUpdateRequest {
                doc_type: "GRN".into(),
                prefix: "GRN-".into(),
                next_number: 1,
                padding: 5,
                yearly_reset: true,
                row_version: None,
            },
        )
        .unwrap();
    assert_eq!(yearly.preview, "GRN-2026-00001");
    assert_eq!(
        t.app.write(|tx| allocate_number(tx, "GRN", 2027)).unwrap(),
        "GRN-2027-00001"
    );
}

#[test]
fn f01_br_003_last_owner_guard() {
    let t = TestApp::new();
    let (owner, setup) = t.setup_owner();
    let owner_id = setup.session.user.id;

    assert_eq!(
        code_of(
            t.app
                .users_deactivate(&owner, UserIdRequest { id: owner_id })
        ),
        ErrorCode::LastOwner
    );
    let demote = |ctx: &Ctx, id: i64, roles: &[&str], active: Option<bool>| {
        t.app.users_update(
            ctx,
            UsersUpdateRequest {
                id,
                full_name: "Shop Owner".into(),
                role_codes: roles.iter().map(|r| (*r).to_string()).collect(),
                is_active: active,
                default_printer_profile_id: None,
                row_version: None,
            },
        )
    };
    assert_eq!(
        code_of(demote(&owner, owner_id, &["MANAGER"], None)),
        ErrorCode::LastOwner
    );
    assert_eq!(
        code_of(demote(&owner, owner_id, &["OWNER"], Some(false))),
        ErrorCode::LastOwner
    );

    // With a second Owner the first can step down.
    let second = t.create_user(&owner, "OWNER2", "OWNER", "2468");
    let user = demote(&owner, owner_id, &["MANAGER"], None).unwrap();
    assert_eq!(user.role_codes, ["MANAGER"]);
    let owner2 = t.login("OWNER2", "owner2-pass").unwrap();
    assert_eq!(
        code_of(
            t.app
                .users_deactivate(&owner2, UserIdRequest { id: second })
        ),
        ErrorCode::LastOwner
    );
    // The Owner role keeps its permissions.
    let err = t
        .app
        .roles_update(
            &owner2,
            RolesUpdateRequest {
                code: "OWNER".into(),
                name: None,
                permissions: vec!["sales.reprint".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
                row_version: None,
            },
        )
        .unwrap_err();
    assert_eq!(err.code, ErrorCode::Validation);
}

#[test]
fn f01_fr_003_deactivated_user_cannot_log_in_and_session_ends() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let id = t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();
    let user = t
        .app
        .users_deactivate(&owner, UserIdRequest { id })
        .unwrap();
    assert!(!user.is_active);
    assert_eq!(
        code_of(t.app.auth_session(&cashier, Empty {})),
        ErrorCode::AuthRequired
    );
    assert_eq!(code_of(t.login("CASH1", "1111")), ErrorCode::AuthInvalid);
}

#[test]
fn rule9_users_create_repeated_request_returns_first_result() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let req = UsersCreateRequest {
        client_request_id: "req-42".into(),
        code: "STORE1".into(),
        full_name: "Store Keeper".into(),
        role_codes: vec!["STOREKEEPER".into()],
        password: "store-pass".into(),
        pin: None,
        default_printer_profile_id: None,
    };
    let first = t.app.users_create(&owner, req.clone()).unwrap();
    let again = t.app.users_create(&owner, req.clone()).unwrap();
    assert_eq!(first, again);
    let count: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM users WHERE code = 'STORE1'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(count, 1);
    // Same code, new request id: a duplicate.
    let dup = t.app.users_create(
        &owner,
        UsersCreateRequest {
            client_request_id: "req-43".into(),
            ..req
        },
    );
    assert_eq!(code_of(dup), ErrorCode::Conflict);
}

#[test]
fn f01_fr_004_roles_create_and_update_with_catalogue_permissions() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let catalogue = t
        .app
        .permissions_catalogue(&owner, Empty {})
        .unwrap()
        .permissions;
    assert!(
        catalogue
            .iter()
            .any(|p| p.key == "settings.*" && p.is_wildcard)
    );

    let bad = t.app.roles_create(
        &owner,
        RolesCreateRequest {
            client_request_id: "r1".into(),
            code: "COUNTER".into(),
            name: "Counter".into(),
            permissions: vec!["sales.everything".into()],
            allows_pin: None,
            idle_minutes: None,
            backdate_days: None,
        },
    );
    assert_eq!(code_of(bad), ErrorCode::Validation);

    let role = t
        .app
        .roles_create(
            &owner,
            RolesCreateRequest {
                client_request_id: "r2".into(),
                code: "counter".into(),
                name: "Counter".into(),
                permissions: vec!["sales.invoice.create".into(), "sales.quotation.*".into()],
                allows_pin: Some(true),
                idle_minutes: Some(10),
                backdate_days: None,
            },
        )
        .unwrap();
    assert_eq!(role.code, "COUNTER");
    let updated = t
        .app
        .roles_update(
            &owner,
            RolesUpdateRequest {
                code: "COUNTER".into(),
                name: Some("Counter staff".into()),
                permissions: vec!["sales.invoice.create".into(), "sales.reprint".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
                row_version: Some(role.row_version),
            },
        )
        .unwrap();
    assert_eq!(
        updated.permissions,
        ["sales.invoice.create", "sales.reprint"]
    );
    assert_eq!(updated.idle_minutes, 10);
    // Stale row_version.
    let stale = t.app.roles_update(
        &owner,
        RolesUpdateRequest {
            code: "COUNTER".into(),
            name: None,
            permissions: vec![],
            allows_pin: None,
            idle_minutes: None,
            backdate_days: None,
            row_version: Some(role.row_version),
        },
    );
    assert_eq!(code_of(stale), ErrorCode::Conflict);
    let diff: String = t.sql(|c| {
        c.query_row(
            "SELECT diff_json FROM audit_log WHERE action = 'role.updated'",
            [],
            |r| r.get(0),
        )
    });
    let diff: serde_json::Value = serde_json::from_str(&diff).unwrap();
    assert_eq!(diff["permissions_added"], json!(["sales.reprint"]));
    assert_eq!(diff["permissions_removed"], json!(["sales.quotation.*"]));
    assert!(
        t.app
            .roles_get(
                &owner,
                RoleCodeRequest {
                    code: "counter".into()
                }
            )
            .is_ok()
    );
}

#[test]
fn f02_fr_001_company_profile_update_and_concurrency() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let empty = t.app.company_get(&owner, Empty {}).unwrap();
    assert_eq!(empty.row_version, 0);
    let saved = t
        .app
        .company_update(
            &owner,
            CompanyUpdateRequest {
                business_name: " Demo Motors ".into(),
                phone1: "011 555 0101".into(),
                row_version: Some(0),
                ..Default::default()
            },
        )
        .unwrap();
    assert_eq!(saved.business_name, "Demo Motors");
    assert_eq!(saved.row_version, 1);
    let stale = t.app.company_update(
        &owner,
        CompanyUpdateRequest {
            business_name: "Other".into(),
            row_version: Some(0),
            ..Default::default()
        },
    );
    assert_eq!(code_of(stale), ErrorCode::Conflict);
    let required = t
        .app
        .company_update(&owner, CompanyUpdateRequest::default());
    assert_eq!(code_of(required), ErrorCode::Validation);
    // The owner logs in again after a restart of the session: profile persists.
    let again = t.login(OWNER_CODE, OWNER_PASSWORD).unwrap();
    assert_eq!(
        t.app.company_get(&again, Empty {}).unwrap().phone1,
        "011 555 0101"
    );
}

#[test]
fn f02_fr_004_printer_profiles_listed() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.sql(|c| {
        c.execute(
            "INSERT INTO printer_profiles (name, kind, columns, created_at, created_by)
             VALUES ('Counter DM', 'DOT_MATRIX', 100, '2026-12-15T00:00:00.000Z', 1)",
            [],
        )?;
        c.execute(
            "INSERT INTO document_printer_map (doc_type, printer_profile_id, copies)
             VALUES ('INVOICE', 1, 2)",
            [],
        )
    });
    let profiles = t
        .app
        .printer_profiles_list(&owner, Empty {})
        .unwrap()
        .profiles;
    assert_eq!(profiles.len(), 1);
    assert!(profiles[0].is_default);
    assert_eq!(profiles[0].columns, Some(100));
    let map = t
        .app
        .document_printer_map_get(&owner, Empty {})
        .unwrap()
        .entries;
    assert_eq!((map[0].doc_type.as_str(), map[0].copies), ("INVOICE", 2));
}

/// A custom role that holds `users.edit`/`roles.edit` (but is not the Owner)
/// and a user holding it, logged in.
fn user_admin(t: &TestApp, owner: &Ctx) -> Ctx {
    t.app
        .roles_create(
            owner,
            RolesCreateRequest {
                client_request_id: "uadmin-role".into(),
                code: "UADMIN".into(),
                name: "User admin".into(),
                permissions: vec![
                    "users.view".into(),
                    "users.edit".into(),
                    "roles.view".into(),
                    "roles.edit".into(),
                    "items.edit".into(),
                ],
                allows_pin: Some(true),
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    t.create_user(owner, "UADM1", "UADMIN", "4321");
    t.login("UADM1", "4321").unwrap()
}

fn create_with(
    t: &TestApp,
    ctx: &Ctx,
    code: &str,
    role: &str,
) -> sl_app::AppResult<sl_contract::dto::User> {
    t.app.users_create(
        ctx,
        UsersCreateRequest {
            client_request_id: format!("c-{code}"),
            code: code.into(),
            full_name: format!("User {code}"),
            role_codes: vec![role.into()],
            password: format!("{}-pass", code.to_lowercase()),
            pin: Some("5555".into()),
            default_printer_profile_id: None,
        },
    )
}

#[test]
fn f01_br_004_only_an_owner_can_assign_the_owner_role() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let admin = user_admin(&t, &owner);
    t.app
        .roles_create(
            &owner,
            RolesCreateRequest {
                client_request_id: "low-role".into(),
                code: "LOW".into(),
                name: "Low".into(),
                permissions: vec!["items.edit".into()],
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
        .unwrap();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cash_id: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM users WHERE code = 'CASH1'", [], |r| {
            r.get(0)
        })
    });

    // Create an Owner: refused. A cashier: fine.
    assert_eq!(
        code_of(create_with(&t, &admin, "BOSS2", "OWNER")),
        ErrorCode::Forbidden
    );
    assert!(create_with(&t, &admin, "LOW2", "LOW").is_ok());
    // Promote an existing user to Owner: refused.
    let promote = t.app.users_update(
        &admin,
        UsersUpdateRequest {
            id: cash_id,
            full_name: "User CASH1".into(),
            role_codes: vec!["OWNER".into()],
            is_active: None,
            default_printer_profile_id: None,
            row_version: None,
        },
    );
    assert_eq!(code_of(promote), ErrorCode::Forbidden);

    // The Owner account itself is out of reach: reset, unlock, deactivate, demote.
    let owner_id: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM users WHERE code = 'OWNER1'", [], |r| {
            r.get(0)
        })
    });
    let reset = t.app.users_reset_secret(
        &admin,
        sl_contract::dto::UsersResetSecretRequest {
            id: owner_id,
            password: Some("take-over-pass".into()),
            pin: None,
        },
    );
    assert_eq!(code_of(reset), ErrorCode::Forbidden);
    assert_eq!(
        code_of(t.app.users_unlock(&admin, UserIdRequest { id: owner_id })),
        ErrorCode::Forbidden
    );
    assert_eq!(
        code_of(
            t.app
                .users_deactivate(&admin, UserIdRequest { id: owner_id })
        ),
        ErrorCode::Forbidden
    );
    assert!(t.login(OWNER_CODE, OWNER_PASSWORD).is_ok());

    // An Owner can.
    assert!(create_with(&t, &owner, "BOSS2", "OWNER").is_ok());
}

#[test]
fn f01_br_004_cannot_assign_a_role_with_permissions_you_lack() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let admin = user_admin(&t, &owner);
    // MANAGER holds permissions UADMIN does not (e.g. sales.invoice.void).
    assert_eq!(
        code_of(create_with(&t, &admin, "MGR9", "MANAGER")),
        ErrorCode::Forbidden
    );
}

#[test]
fn f01_fr_004_roles_cannot_grant_permissions_the_caller_lacks() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let admin = user_admin(&t, &owner);
    let create = |id: &str, perms: Vec<&str>| {
        t.app.roles_create(
            &admin,
            RolesCreateRequest {
                client_request_id: id.into(),
                code: id.to_uppercase(),
                name: id.into(),
                permissions: perms.into_iter().map(String::from).collect(),
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
    };
    // Held by the caller: fine. Not held, or covered only by a wildcard they lack: refused.
    assert!(create("ok-role", vec!["items.edit", "users.view"]).is_ok());
    for perms in [
        vec!["gl.year.close"],
        vec!["items.edit", "backup.restore"],
        vec!["settings.*"],
        vec!["users.*"],
    ] {
        assert_eq!(
            code_of(create("bad-role", perms.clone())),
            ErrorCode::Forbidden,
            "{perms:?}"
        );
    }

    // Updating: adding a permission they lack is refused; removing is fine.
    let role = t
        .app
        .roles_get(
            &admin,
            RoleCodeRequest {
                code: "OK-ROLE".into(),
            },
        )
        .unwrap();
    let update = |perms: Vec<&str>| {
        t.app.roles_update(
            &admin,
            RolesUpdateRequest {
                code: "OK-ROLE".into(),
                name: None,
                permissions: perms.into_iter().map(String::from).collect(),
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
                row_version: Some(role.row_version),
            },
        )
    };
    assert_eq!(
        code_of(update(vec!["items.edit", "gl.journal"])),
        ErrorCode::Forbidden
    );
    assert!(update(vec!["items.edit"]).is_ok());
}

/// F01-BR-005 / F04-BR-003: Owner-only rights by name (not only wildcards) are
/// refused on a custom role, both on create and on update.
#[test]
fn f01_br_005_named_owner_only_permission_refused_on_custom_role() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let create = |code: &str, perms: &[&str]| {
        t.app.roles_create(
            &owner,
            RolesCreateRequest {
                client_request_id: format!("req-{code}"),
                code: code.into(),
                name: code.into(),
                permissions: perms.iter().map(|p| (*p).to_string()).collect(),
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
    };
    for name in [
        "items.last_cost.approve",
        "stock.opening.approve",
        "gl.year.close",
        "backup.restore",
        "audit.view",
    ] {
        assert_eq!(
            code_of(create("NAMED", &[name])),
            ErrorCode::Validation,
            "{name} must be refused on create"
        );
    }

    let role = create("STOREMAN", &["items.edit"]).unwrap();
    let named_update = t.app.roles_update(
        &owner,
        RolesUpdateRequest {
            code: "STOREMAN".into(),
            name: None,
            permissions: vec!["items.edit".into(), "audit.view".into()],
            allows_pin: None,
            idle_minutes: None,
            backdate_days: None,
            row_version: Some(role.row_version),
        },
    );
    assert_eq!(code_of(named_update), ErrorCode::Validation);
    let stored = t
        .app
        .roles_get(
            &owner,
            RoleCodeRequest {
                code: "STOREMAN".into(),
            },
        )
        .unwrap();
    assert_eq!(stored.permissions, ["items.edit"], "stored grant unchanged");
}

/// F01-BR-004 / users-and-roles §2: a wildcard cannot carry an Owner-only
/// right, so `items.*` on a custom role never approves last-cost changes.
#[test]
fn f01_br_004_wildcard_cannot_grant_owner_only_permission() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let create = |code: &str, perms: &[&str]| {
        t.app.roles_create(
            &owner,
            RolesCreateRequest {
                client_request_id: format!("req-{code}"),
                code: code.into(),
                name: code.into(),
                permissions: perms.iter().map(|p| (*p).to_string()).collect(),
                allows_pin: None,
                idle_minutes: None,
                backdate_days: None,
            },
        )
    };
    for wild in ["items.*", "gl.*", "audit.*", "settings.*", "roles.*"] {
        assert_eq!(
            code_of(create("WILDCARD", &[wild])),
            ErrorCode::Validation,
            "{wild} must be refused on create"
        );
    }

    let role = create("STOREMAN", &["items.edit"]).unwrap();
    let update = t.app.roles_update(
        &owner,
        RolesUpdateRequest {
            code: "STOREMAN".into(),
            name: None,
            permissions: vec!["items.*".into()],
            allows_pin: None,
            idle_minutes: None,
            backdate_days: None,
            row_version: Some(role.row_version),
        },
    );
    assert_eq!(code_of(update), ErrorCode::Validation, "refused on update");
    let stored = t
        .app
        .roles_get(
            &owner,
            RoleCodeRequest {
                code: "STOREMAN".into(),
            },
        )
        .unwrap();
    assert_eq!(stored.permissions, ["items.edit"], "stored grant unchanged");
}

#[test]
fn f02_fr_008_module_switches_default_on_and_can_be_turned_off() {
    let t = TestApp::new();
    let (owner, setup) = t.setup_owner();
    for key in ["modules.vehicles", "modules.mechanics", "modules.insurance"] {
        assert_eq!(setup.session.settings[key], json!(true), "{key}");
        set(&t, &owner, key, json!(false)).unwrap();
        let all = t.app.settings_get_all(&owner, Empty {}).unwrap().settings;
        let def = all.iter().find(|s| s.key == key).unwrap();
        assert_eq!(def.value, json!(false), "{key}");
        assert_eq!(def.default, json!(true), "{key}");
    }
}
