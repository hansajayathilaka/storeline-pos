//! F16-FR-024 recurring voucher templates at service level: generation of due months
//! (F16-BR-011), posting a draft as a dated voucher, skipping a draft (F16-BR-012),
//! validation, the Owner-only template rights, and the integrity checks after posting.

#![allow(clippy::unwrap_used, clippy::expect_used)]

mod common;

use common::*;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    BankAccountCreateRequest, Empty, RecurringGenerateRequest, RecurringInstancesRequest,
    RecurringLineInput, RecurringPostRequest, RecurringSkipRequest, RecurringTemplateCreateRequest,
    RecurringTemplateInput, RecurringTemplateUpdateRequest,
};
use sl_testkit::assert_integrity;

fn account_id(f: &Fx, code: &str) -> i64 {
    f.t.sql(|c| {
        c.query_row("SELECT id FROM gl_accounts WHERE code = ?1", [code], |r| {
            r.get(0)
        })
    })
}

fn bank_gl_account(f: &Fx, bank_id: i64) -> i64 {
    f.t.sql(|c| {
        c.query_row(
            "SELECT gl_account_id FROM bank_accounts WHERE id = ?1",
            [bank_id],
            |r| r.get(0),
        )
    })
}

fn new_bank(f: &Fx) -> i64 {
    f.t.app
        .bank_accounts_create(
            &f.owner,
            BankAccountCreateRequest {
                client_request_id: "recurring-bank".into(),
                name: "Recurring bank".into(),
                bank_id: None,
                branch: None,
                account_no: "REC-001".into(),
                next_cheque_no: Some(1),
            },
        )
        .unwrap()
        .id
}

/// Monthly rent of 25,000.00 by bank transfer, due on the 5th, from 2026-04.
fn rent_input(f: &Fx, bank: i64) -> RecurringTemplateInput {
    RecurringTemplateInput {
        code: "rent".into(),
        name: "Shop rent".into(),
        kind: "PAYMENT".into(),
        method: "BANK_TRANSFER".into(),
        cash_account_id: None,
        bank_account_id: Some(bank),
        payee: Some("Landlord".into()),
        day_of_month: 5,
        start_period: "2026-04".into(),
        end_period: None,
        is_active: true,
        lines: vec![RecurringLineInput {
            account_id: account_id(f, "6100"),
            description: Some("Monthly rent".into()),
            amount: 2_500_000,
        }],
    }
}

fn create_rent(f: &Fx, bank: i64) -> sl_contract::dto::RecurringTemplate {
    f.t.app
        .recurring_template_create(
            &f.owner,
            RecurringTemplateCreateRequest {
                client_request_id: "rent-create".into(),
                template: rent_input(f, bank),
            },
        )
        .unwrap()
}

fn generate(f: &Fx, key: &str, as_of: &str) -> sl_contract::dto::RecurringGenerateResponse {
    f.t.app
        .recurring_generate(
            &f.owner,
            RecurringGenerateRequest {
                client_request_id: key.into(),
                as_of: as_of.into(),
            },
        )
        .unwrap()
}

/// F16-BR-011: one draft per due month; a repeat run with the same or a new key adds nothing
/// for months already drafted; a month becomes due only on its due day.
#[test]
fn f16_br_011_generation_makes_one_draft_per_due_month() {
    let f = fx();
    let bank = new_bank(&f);
    let rent = create_rent(&f, bank);
    assert_eq!(rent.total, 2_500_000);
    assert_eq!(rent.lines.len(), 1);

    let first = generate(&f, "gen-june-4", "2026-06-04");
    assert_eq!(first.created, 2, "April and May are due by 4 June");
    let again = generate(&f, "gen-june-4-again", "2026-06-04");
    assert_eq!(again.created, 0, "the same months are not drafted twice");
    let later = generate(&f, "gen-june-5", "2026-06-05");
    assert_eq!(later.created, 1, "June is due on the 5th");
    assert_eq!(later.drafts.len(), 3);
    assert!(
        later
            .drafts
            .iter()
            .all(|d| d.status == "DRAFT" && d.total == 2_500_000)
    );
    assert_integrity(&f.t.db).unwrap();
}

/// F16-FR-024: a draft posts as an ordinary voucher dated on its due date, Dr the rent account,
/// Cr the bank's GL account; the draft becomes POSTED and cannot be posted or skipped again.
#[test]
fn f16_fr_024_posting_a_draft_records_a_dated_voucher_once() {
    let f = fx();
    let bank = new_bank(&f);
    create_rent(&f, bank);
    generate(&f, "gen-post", "2026-05-05");
    let drafts =
        f.t.app
            .recurring_instances_list(
                &f.owner,
                RecurringInstancesRequest {
                    status: Some("DRAFT".into()),
                    template_id: None,
                },
            )
            .unwrap()
            .instances;
    let april = drafts
        .iter()
        .find(|d| d.period == "2026-04")
        .unwrap()
        .clone();
    assert_eq!(april.due_date, "2026-04-05");

    let posted =
        f.t.app
            .recurring_instance_post(
                &f.owner,
                RecurringPostRequest {
                    client_request_id: "post-april".into(),
                    instance_id: april.id,
                },
            )
            .unwrap();
    assert_eq!(posted.status, "POSTED");
    let voucher_id = posted.gl_voucher_id.expect("voucher linked");
    assert!(
        posted
            .voucher_number
            .as_deref()
            .is_some_and(|n| n.starts_with("PV-"))
    );

    // Look the ids up before the query: a `sql` closure must not call back into the test db.
    let rent_account = account_id(&f, "6100");
    let bank_account = bank_gl_account(&f, bank);
    let (date, debit_rent, credit_bank): (String, i64, i64) = f.t.sql(|c| {
        c.query_row(
            "SELECT v.business_date,
                    (SELECT COALESCE(SUM(debit), 0) FROM journal_lines jl WHERE jl.entry_id = v.journal_entry_id AND jl.account_id = ?2),
                    (SELECT COALESCE(SUM(credit), 0) FROM journal_lines jl WHERE jl.entry_id = v.journal_entry_id AND jl.account_id = ?3)
             FROM gl_vouchers v WHERE v.id = ?1",
            rusqlite::params![voucher_id, rent_account, bank_account],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )
    });
    assert_eq!(date, "2026-04-05");
    assert_eq!(debit_rent, 2_500_000);
    assert_eq!(credit_bank, 2_500_000);

    let again =
        f.t.app
            .recurring_instance_post(
                &f.owner,
                RecurringPostRequest {
                    client_request_id: "post-april-again".into(),
                    instance_id: april.id,
                },
            )
            .unwrap_err();
    assert_err_code(&again, ErrorCode::Conflict);
    let skip =
        f.t.app
            .recurring_instance_skip(
                &f.owner,
                RecurringSkipRequest {
                    client_request_id: "skip-april".into(),
                    instance_id: april.id,
                    reason: "Already paid".into(),
                },
            )
            .unwrap_err();
    assert_err_code(&skip, ErrorCode::Conflict);
    assert_integrity(&f.t.db).unwrap();
}

/// F16-BR-012: a skipped month needs a reason of 3 to 200 characters, is final, and is not
/// posted later.
#[test]
fn f16_br_012_skip_needs_a_reason_and_is_final() {
    let f = fx();
    let bank = new_bank(&f);
    create_rent(&f, bank);
    generate(&f, "gen-skip", "2026-05-05");
    let draft =
        f.t.app
            .recurring_instances_list(&f.owner, RecurringInstancesRequest::default())
            .unwrap()
            .instances
            .into_iter()
            .find(|d| d.period == "2026-05")
            .unwrap();
    let short =
        f.t.app
            .recurring_instance_skip(
                &f.owner,
                RecurringSkipRequest {
                    client_request_id: "skip-short".into(),
                    instance_id: draft.id,
                    reason: "no".into(),
                },
            )
            .unwrap_err();
    assert_err_code(&short, ErrorCode::Validation);

    let skipped =
        f.t.app
            .recurring_instance_skip(
                &f.owner,
                RecurringSkipRequest {
                    client_request_id: "skip-may".into(),
                    instance_id: draft.id,
                    reason: "Landlord waived May".into(),
                },
            )
            .unwrap();
    assert_eq!(skipped.status, "SKIPPED");
    assert_eq!(skipped.skip_reason.as_deref(), Some("Landlord waived May"));
    let post =
        f.t.app
            .recurring_instance_post(
                &f.owner,
                RecurringPostRequest {
                    client_request_id: "post-may".into(),
                    instance_id: draft.id,
                },
            )
            .unwrap_err();
    assert_err_code(&post, ErrorCode::Conflict);
    assert_integrity(&f.t.db).unwrap();
}

/// F16-FR-024: a template is checked before it is stored: a cash method needs a cash account,
/// the code is unique, and a stale update is refused.
#[test]
fn f16_fr_024_template_rules_and_stale_updates_are_refused() {
    let f = fx();
    let bank = new_bank(&f);
    let mut wrong = rent_input(&f, bank);
    wrong.method = "CASH".into();
    let err =
        f.t.app
            .recurring_template_create(
                &f.owner,
                RecurringTemplateCreateRequest {
                    client_request_id: "rent-cash-bank".into(),
                    template: wrong,
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Validation);

    let rent = create_rent(&f, bank);
    let dup =
        f.t.app
            .recurring_template_create(
                &f.owner,
                RecurringTemplateCreateRequest {
                    client_request_id: "rent-dup".into(),
                    template: rent_input(&f, bank),
                },
            )
            .unwrap_err();
    assert_err_code(&dup, ErrorCode::Conflict);

    let mut raised = rent_input(&f, bank);
    raised.lines[0].amount = 2_600_000;
    let updated =
        f.t.app
            .recurring_template_update(
                &f.owner,
                RecurringTemplateUpdateRequest {
                    id: rent.id,
                    row_version: rent.row_version,
                    template: raised.clone(),
                },
            )
            .unwrap();
    assert_eq!(updated.total, 2_600_000);
    assert_eq!(updated.row_version, rent.row_version + 1);
    let stale =
        f.t.app
            .recurring_template_update(
                &f.owner,
                RecurringTemplateUpdateRequest {
                    id: rent.id,
                    row_version: rent.row_version,
                    template: raised,
                },
            )
            .unwrap_err();
    assert_err_code(&stale, ErrorCode::Conflict);
}

/// F16-FR-024: template maintenance is Owner-only; generation takes a run date that is not in
/// the future; the list needs the GL view.
#[test]
fn f16_fr_024_cashier_cannot_maintain_templates_and_future_runs_are_refused() {
    let f = fx();
    let bank = new_bank(&f);
    let err =
        f.t.app
            .recurring_template_create(
                &f.cashier,
                RecurringTemplateCreateRequest {
                    client_request_id: "cashier-rent".into(),
                    template: rent_input(&f, bank),
                },
            )
            .unwrap_err();
    assert_err_code(&err, ErrorCode::Forbidden);

    create_rent(&f, bank);
    let future =
        f.t.app
            .recurring_generate(
                &f.owner,
                RecurringGenerateRequest {
                    client_request_id: "gen-future".into(),
                    as_of: "2027-01-05".into(),
                },
            )
            .unwrap_err();
    assert_err_code(&future, ErrorCode::Validation);
    let templates =
        f.t.app
            .recurring_templates_list(&f.owner, Empty {})
            .unwrap();
    assert_eq!(templates.templates.len(), 1);
}
