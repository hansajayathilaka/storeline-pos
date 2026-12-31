//! F16 chart of accounts (F16-FR-001), posting map (F16-FR-002) and bank and
//! cash accounts (F16-FR-003).
//!
//! Account rules: the code is 4 to 6 digits and unique; the code and type of an
//! account with postings are frozen; an account with postings cannot be
//! deleted (there is no delete command; the database refuses it too); control
//! accounts stay active; an account named by the posting map or by a bank or
//! cash account cannot be deactivated, because posting would break.

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ledger::gl_error;
use crate::ports::{
    AccountFields, AccountRow, BankAccountFields, BankAccountRow, CashAccountRow, NewAccount,
    PostingMapRow, Tx,
};
use serde_json::json;
use sl_contract::dto::{
    BankAccount, BankAccountCreateRequest, BankAccountUpdateRequest, BankAccountsListRequest,
    BankAccountsListResponse, CashAccount, CashAccountCreateRequest, CashAccountUpdateRequest,
    CashAccountsListRequest, CashAccountsListResponse, Empty, FieldError, GlAccount,
    GlAccountCreateRequest, GlAccountUpdateRequest, GlAccountsListRequest, GlAccountsListResponse,
    PostingKeyInfo, PostingMapEntry, PostingMapResponse, PostingMapUpdateRequest,
    PostingMapValidateResponse,
};
use sl_contract::permissions::{
    CHEQUES_MANAGE, COMMISSION_PAY, GL_ACCOUNTS_MANAGE, GL_BANK_RECONCILE, GL_JOURNAL, GL_VIEW,
    GL_VOUCHER, PAYABLES_ADJUST, PAYABLES_PAYMENT, RECEIVABLES_ADJUST,
};
use sl_domain::gl::{self, AccountType};

/// Who may list the chart: the ledger viewers and the screens that choose an account for
/// a posting (vouchers, journals, customer and supplier notes, supplier bills). The lists
/// hold no balances, so they show no ledger figures to a user without `gl.view`.
const CHART_LIST: &[&str] = &[
    GL_VIEW,
    GL_ACCOUNTS_MANAGE,
    GL_VOUCHER,
    GL_JOURNAL,
    PAYABLES_ADJUST,
    RECEIVABLES_ADJUST,
];

/// Who may list the cash accounts: also the cash book, supplier payments and commission
/// payments.
const CASH_LIST: &[&str] = &[
    GL_VIEW,
    GL_ACCOUNTS_MANAGE,
    GL_VOUCHER,
    GL_BANK_RECONCILE,
    PAYABLES_PAYMENT,
    COMMISSION_PAY,
];

/// Who may list the bank accounts: as [`CASH_LIST`], and the cheque deposit.
const BANK_LIST: &[&str] = &[
    GL_VIEW,
    GL_ACCOUNTS_MANAGE,
    GL_VOUCHER,
    GL_BANK_RECONCILE,
    PAYABLES_PAYMENT,
    COMMISSION_PAY,
    CHEQUES_MANAGE,
];

pub(crate) fn account_dto(a: &AccountRow) -> GlAccount {
    GlAccount {
        id: a.id,
        code: a.code.clone(),
        name: a.name.clone(),
        account_type: a.account_type.clone(),
        sub_type: a.sub_type.clone(),
        parent_id: a.parent_id,
        is_control: a.is_control,
        control_kind: a.control_kind.clone(),
        is_cash: a.is_cash,
        is_bank: a.is_bank,
        allow_manual: a.allow_manual,
        is_active: a.is_active,
        has_postings: a.has_postings,
        row_version: a.row_version,
    }
}

fn bank_dto(b: &BankAccountRow) -> BankAccount {
    BankAccount {
        id: b.id,
        name: b.name.clone(),
        bank_id: b.bank_id,
        bank_name: b.bank_name.clone(),
        branch: b.branch.clone(),
        account_no: b.account_no.clone(),
        gl_account_id: b.gl_account_id,
        gl_account_code: b.gl_account_code.clone(),
        next_cheque_no: b.next_cheque_no,
        is_active: b.is_active,
        row_version: b.row_version,
    }
}

fn cash_dto(c: &CashAccountRow) -> CashAccount {
    CashAccount {
        id: c.id,
        name: c.name.clone(),
        gl_account_id: c.gl_account_id,
        gl_account_code: c.gl_account_code.clone(),
        is_active: c.is_active,
        row_version: c.row_version,
    }
}

/// The account types a request may name, with the sub-type check.
fn account_type_of(value: &str) -> AppResult<AccountType> {
    AccountType::parse(value.trim()).ok_or_else(|| {
        AppError::invalid(
            "type",
            "INVALID_TYPE",
            "Type must be ASSET, LIABILITY, EQUITY, INCOME or EXPENSE",
        )
    })
}

/// A parent must exist, be active and have the same type as the child.
fn check_parent(tx: &dyn Tx, parent_id: i64, account_type: AccountType) -> AppResult<()> {
    let parent = tx
        .gl()
        .account(parent_id)?
        .ok_or_else(|| AppError::invalid("parent_id", "NOT_FOUND", "Parent account not found"))?;
    if !parent.is_active {
        return Err(AppError::invalid(
            "parent_id",
            "INACTIVE",
            "The parent account is inactive",
        ));
    }
    if parent.account_type != account_type.as_str() {
        return Err(AppError::invalid(
            "parent_id",
            "TYPE_MISMATCH",
            "The parent account must have the same type",
        ));
    }
    Ok(())
}

/// Why a posting key cannot map to this account, or `None`. The account must exist, be
/// active and have the key's type, and a key that posts to a control sub-ledger needs
/// that control account (F16-FR-002).
fn mapping_problem(tx: &dyn Tx, key: &str, account_id: i64) -> AppResult<Option<String>> {
    let spec = gl::posting_key(key).ok_or_else(|| {
        AppError::invalid(
            "event_key",
            "UNKNOWN_KEY",
            format!("Unknown posting key {key}"),
        )
    })?;
    let account = tx.gl().account(account_id)?;
    Ok(match account {
        None => Some("The account does not exist".to_string()),
        Some(a) if !a.is_active => Some(format!("Account {} is inactive", a.code)),
        Some(a) if a.account_type != spec.expected.as_str() => Some(format!(
            "Account {} is {}, but this key needs {}",
            a.code,
            a.account_type,
            spec.expected.as_str()
        )),
        Some(a) => match spec.control {
            Some(kind) if a.control_kind.as_deref() != Some(kind) => Some(format!(
                "Account {} is not the {kind} control account, which this key needs",
                a.code
            )),
            _ => None,
        },
    })
}

fn bank_name_label(name: &str) -> String {
    format!("Bank – {name}")
}

impl App {
    pub fn gl_accounts_list(
        &self,
        ctx: &Ctx,
        req: GlAccountsListRequest,
    ) -> AppResult<GlAccountsListResponse> {
        self.authorize_any(ctx, CHART_LIST)?;
        let accounts = self.read(|tx| {
            tx.gl().accounts(
                req.include_inactive.unwrap_or(false),
                req.account_type.as_deref(),
            )
        })?;
        Ok(GlAccountsListResponse {
            accounts: accounts.iter().map(account_dto).collect(),
        })
    }

    pub fn gl_accounts_create(
        &self,
        ctx: &Ctx,
        req: GlAccountCreateRequest,
    ) -> AppResult<GlAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let code = gl::validate_code(&req.code).map_err(gl_error)?;
        let name = gl::validate_name(&req.name).map_err(gl_error)?;
        let account_type = account_type_of(&req.account_type)?;
        let sub_type = req.sub_type.trim().to_string();
        gl::validate_sub_type(account_type, &sub_type).map_err(gl_error)?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "gl_accounts_create",
                actor.user_id,
                &at,
                || {
                    if tx.gl().account_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Account code {code} is already used"
                        )));
                    }
                    if let Some(parent) = req.parent_id {
                        check_parent(tx, parent, account_type)?;
                    }
                    let id = tx.gl().insert_account(
                        &NewAccount {
                            code: &code,
                            name: &name,
                            account_type: account_type.as_str(),
                            sub_type: &sub_type,
                            parent_id: req.parent_id,
                            allow_manual: req.allow_manual.unwrap_or(true),
                            is_cash: false,
                            is_bank: false,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    let mut diff = Diff::default();
                    diff.set("code", &code);
                    diff.set("name", &name);
                    diff.set("type", &account_type.as_str());
                    diff.set("sub_type", &sub_type);
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "gl_account.created", "gl_account");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .gl()
                        .account(id)?
                        .ok_or_else(|| AppError::internal("new account vanished"))?;
                    Ok(account_dto(&saved))
                },
            )
        })
    }

    pub fn gl_accounts_update(
        &self,
        ctx: &Ctx,
        req: GlAccountUpdateRequest,
    ) -> AppResult<GlAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .gl()
                .account(req.id)?
                .ok_or_else(|| AppError::not_found("Account not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("account"));
            }

            let code = match &req.code {
                Some(c) => gl::validate_code(c).map_err(gl_error)?,
                None => before.code.clone(),
            };
            let name = match &req.name {
                Some(n) => gl::validate_name(n).map_err(gl_error)?,
                None => before.name.clone(),
            };
            let account_type = match &req.account_type {
                Some(t) => account_type_of(t)?,
                None => AccountType::parse(&before.account_type)
                    .ok_or_else(|| AppError::internal("stored account type is invalid"))?,
            };
            let sub_type = req
                .sub_type
                .as_ref()
                .map_or_else(|| before.sub_type.clone(), |s| s.trim().to_string());
            gl::validate_sub_type(account_type, &sub_type).map_err(gl_error)?;
            let parent_id = if req.clear_parent.unwrap_or(false) {
                None
            } else {
                req.parent_id.or(before.parent_id)
            };
            if parent_id == Some(req.id) {
                return Err(AppError::invalid(
                    "parent_id",
                    "SELF_PARENT",
                    "An account cannot be its own parent",
                ));
            }
            if parent_id != before.parent_id
                && let Some(p) = parent_id
            {
                check_parent(tx, p, account_type)?;
            }
            let allow_manual = req.allow_manual.unwrap_or(before.allow_manual);
            let is_active = req.is_active.unwrap_or(before.is_active);

            // Frozen once the account has postings (F16-FR-001).
            if before.has_postings {
                if code != before.code {
                    return Err(AppError::conflict(
                        "The code of an account with postings cannot change",
                    ));
                }
                if account_type.as_str() != before.account_type {
                    return Err(AppError::conflict(
                        "The type of an account with postings cannot change",
                    ));
                }
            }
            if code != before.code && tx.gl().account_by_code(&code)?.is_some() {
                return Err(AppError::conflict(format!(
                    "Account code {code} is already used"
                )));
            }
            if before.is_control && account_type.as_str() != before.account_type {
                return Err(AppError::conflict("A control account keeps its type"));
            }
            if !is_active && before.is_active {
                if before.is_control {
                    return Err(AppError::conflict("A control account must stay active"));
                }
                if tx.gl().account_is_referenced(req.id)? {
                    return Err(AppError::conflict(
                        "The account is used by the posting map or a bank or cash account and cannot be deactivated",
                    )
                    .with_details(json!({ "reason": "ACCOUNT_REFERENCED" })));
                }
            }
            if is_active && !before.is_active
                && let Some(p) = parent_id
                && !tx.gl().account(p)?.is_some_and(|a| a.is_active)
            {
                return Err(AppError::conflict(
                    "Reactivate the parent account first",
                ));
            }

            tx.gl().update_account(
                req.id,
                &AccountFields {
                    code: &code,
                    name: &name,
                    account_type: account_type.as_str(),
                    sub_type: &sub_type,
                    parent_id,
                    allow_manual,
                    is_active,
                },
                &at,
                actor.user_id,
            )?;
            let after = tx
                .gl()
                .account(req.id)?
                .ok_or_else(|| AppError::internal("account vanished"))?;

            let mut diff = Diff::default();
            diff.field("code", &before.code, &after.code);
            diff.field("name", &before.name, &after.name);
            diff.field("type", &before.account_type, &after.account_type);
            diff.field("sub_type", &before.sub_type, &after.sub_type);
            diff.field("parent_id", &before.parent_id, &after.parent_id);
            diff.field("allow_manual", &before.allow_manual, &after.allow_manual);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "gl_account.updated", "gl_account");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(account_dto(&after))
        })
    }

    pub fn posting_map_get(&self, ctx: &Ctx, _req: Empty) -> AppResult<PostingMapResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        self.read(|tx| posting_map_response(tx))
    }

    /// Replace the mapping of each listed key (F16-FR-002). A key must exist in
    /// the catalogue and its account must have the key's type.
    pub fn posting_map_update(
        &self,
        ctx: &Ctx,
        req: PostingMapUpdateRequest,
    ) -> AppResult<PostingMapResponse> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx.gl().posting_map()?;
            let mut errors = Vec::new();
            for (i, entry) in req.entries.iter().enumerate() {
                if gl::posting_key(&entry.event_key).is_none() {
                    errors.push(field_error(
                        &entry.event_key,
                        "UNKNOWN_KEY",
                        "Unknown posting key",
                    ));
                    continue;
                }
                if let Some(problem) = mapping_problem(tx, &entry.event_key, entry.account_id)? {
                    errors.push(FieldError {
                        field: entry.event_key.clone(),
                        line_no: Some(i32::try_from(i + 1).unwrap_or(i32::MAX)),
                        code: "MAPPING_INVALID".to_string(),
                        message: problem,
                    });
                }
            }
            if !errors.is_empty() {
                return Err(AppError::fields(errors));
            }
            for entry in &req.entries {
                let qualifier = entry
                    .qualifier
                    .as_deref()
                    .map(str::trim)
                    .filter(|q| !q.is_empty());
                tx.gl().upsert_posting_map(
                    &entry.event_key,
                    qualifier,
                    entry.account_id,
                    &at,
                    actor.user_id,
                )?;
            }
            let after = tx.gl().posting_map()?;
            let mut diff = Diff::default();
            diff.field(
                "mapping",
                &mapping_snapshot(&before),
                &mapping_snapshot(&after),
            );
            if !diff.is_empty() {
                let rec = {
                    let mut r =
                        self.audit_record(ctx, actor.user_id, "posting_map.updated", "posting_map");
                    r.diff_json = diff.to_json();
                    r
                };
                tx.audit().insert(&rec)?;
            }
            posting_map_response(tx)
        })
    }

    /// Go-live check (F16-FR-002): every catalogue key must be mapped to an
    /// account of its type. Bank-linked keys need a mapping too.
    pub fn posting_map_validate(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<PostingMapValidateResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        self.read(|tx| {
            let mut errors = Vec::new();
            for spec in gl::POSTING_KEYS {
                match tx.gl().posting_account(spec.key, None)? {
                    None => errors.push(field_error(
                        spec.key,
                        "UNMAPPED",
                        if spec.bank_linked {
                            "Map this key to the bank account it posts to"
                        } else {
                            "This key has no account"
                        },
                    )),
                    Some(account_id) => {
                        if let Some(problem) = mapping_problem(tx, spec.key, account_id)? {
                            errors.push(FieldError {
                                field: spec.key.to_string(),
                                line_no: None,
                                code: "MAPPING_INVALID".to_string(),
                                message: problem,
                            });
                        }
                    }
                }
            }
            Ok(PostingMapValidateResponse {
                valid: errors.is_empty(),
                errors,
            })
        })
    }

    pub fn bank_accounts_list(
        &self,
        ctx: &Ctx,
        req: BankAccountsListRequest,
    ) -> AppResult<BankAccountsListResponse> {
        self.authorize_any(ctx, BANK_LIST)?;
        let rows = self.read(|tx| tx.gl().bank_accounts(req.include_inactive.unwrap_or(false)))?;
        Ok(BankAccountsListResponse {
            bank_accounts: rows.iter().map(bank_dto).collect(),
        })
    }

    /// Creates the bank account and its own GL account in 1100–1199 (F16 §4).
    pub fn bank_accounts_create(
        &self,
        ctx: &Ctx,
        req: BankAccountCreateRequest,
    ) -> AppResult<BankAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let name = require_text("name", &req.name, "Name")?;
        let account_no = require_text("account_no", &req.account_no, "Account number")?;
        if req.next_cheque_no.is_some_and(|n| n < 1) {
            return Err(AppError::invalid(
                "next_cheque_no",
                "OUT_OF_RANGE",
                "The next cheque number must be 1 or more",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "bank_accounts_create",
                actor.user_id,
                &at,
                || {
                    let code = tx.gl().next_free_code(1100, 1199)?.ok_or_else(|| {
                        AppError::conflict("No free bank account code is left (1100–1199)")
                    })?;
                    let gl_name = bank_name_label(&name);
                    let gl_id = tx.gl().insert_account(
                        &NewAccount {
                            code: &code,
                            name: &gl_name,
                            account_type: AccountType::Asset.as_str(),
                            sub_type: "BANK",
                            parent_id: None,
                            allow_manual: true,
                            is_cash: false,
                            is_bank: true,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    let id = tx.gl().insert_bank_account(
                        gl_id,
                        &BankAccountFields {
                            name: &name,
                            bank_id: req.bank_id,
                            branch: req.branch.as_deref(),
                            account_no: &account_no,
                            next_cheque_no: req.next_cheque_no,
                            is_active: true,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    let mut diff = Diff::default();
                    diff.set("name", &name);
                    diff.set("account_no", &account_no);
                    diff.set("gl_account", &code);
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "bank_account.created",
                        "bank_account",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .gl()
                        .bank_account(id)?
                        .ok_or_else(|| AppError::internal("new bank account vanished"))?;
                    Ok(bank_dto(&saved))
                },
            )
        })
    }

    pub fn bank_accounts_update(
        &self,
        ctx: &Ctx,
        req: BankAccountUpdateRequest,
    ) -> AppResult<BankAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .gl()
                .bank_account(req.id)?
                .ok_or_else(|| AppError::not_found("Bank account not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("bank account"));
            }
            let name = match &req.name {
                Some(n) => require_text("name", n, "Name")?,
                None => before.name.clone(),
            };
            let account_no = match &req.account_no {
                Some(n) => require_text("account_no", n, "Account number")?,
                None => before.account_no.clone(),
            };
            let next_cheque_no = match req.next_cheque_no {
                Some(n) => {
                    if n < 1 {
                        return Err(AppError::invalid(
                            "next_cheque_no",
                            "OUT_OF_RANGE",
                            "The next cheque number must be 1 or more",
                        ));
                    }
                    if before.next_cheque_no.is_some_and(|cur| n < cur) {
                        return Err(AppError::invalid(
                            "next_cheque_no",
                            "BELOW_LAST_USED",
                            "Cheque numbers cannot move back; the next number must not be lower than the current one",
                        ));
                    }
                    Some(n)
                }
                None => before.next_cheque_no,
            };
            let is_active = req.is_active.unwrap_or(before.is_active);
            tx.gl().update_bank_account(
                req.id,
                &BankAccountFields {
                    name: &name,
                    bank_id: req.bank_id.or(before.bank_id),
                    branch: req.branch.as_deref().or(before.branch.as_deref()),
                    account_no: &account_no,
                    next_cheque_no,
                    is_active,
                },
                &at,
                actor.user_id,
            )?;
            let after = tx
                .gl()
                .bank_account(req.id)?
                .ok_or_else(|| AppError::internal("bank account vanished"))?;
            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("account_no", &before.account_no, &after.account_no);
            diff.field("next_cheque_no", &before.next_cheque_no, &after.next_cheque_no);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "bank_account.updated", "bank_account");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.gl_account_code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(bank_dto(&after))
        })
    }

    pub fn cash_accounts_list(
        &self,
        ctx: &Ctx,
        req: CashAccountsListRequest,
    ) -> AppResult<CashAccountsListResponse> {
        self.authorize_any(ctx, CASH_LIST)?;
        let rows = self.read(|tx| tx.gl().cash_accounts(req.include_inactive.unwrap_or(false)))?;
        Ok(CashAccountsListResponse {
            cash_accounts: rows.iter().map(cash_dto).collect(),
        })
    }

    /// Creates a cash account (counter, petty cash) with its GL account in
    /// 1000–1099 (F16 §4).
    pub fn cash_accounts_create(
        &self,
        ctx: &Ctx,
        req: CashAccountCreateRequest,
    ) -> AppResult<CashAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let name = require_text("name", &req.name, "Name")?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "cash_accounts_create",
                actor.user_id,
                &at,
                || {
                    let code = tx.gl().next_free_code(1000, 1099)?.ok_or_else(|| {
                        AppError::conflict("No free cash account code is left (1000–1099)")
                    })?;
                    let gl_id = tx.gl().insert_account(
                        &NewAccount {
                            code: &code,
                            name: &name,
                            account_type: AccountType::Asset.as_str(),
                            sub_type: "CASH",
                            parent_id: None,
                            allow_manual: true,
                            is_cash: true,
                            is_bank: false,
                        },
                        &at,
                        actor.user_id,
                    )?;
                    let id = tx
                        .gl()
                        .insert_cash_account(gl_id, &name, &at, actor.user_id)?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "cash_account.created",
                        "cash_account",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = {
                        let mut d = Diff::default();
                        d.set("name", &name);
                        d.to_json()
                    };
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .gl()
                        .cash_account(id)?
                        .ok_or_else(|| AppError::internal("new cash account vanished"))?;
                    Ok(cash_dto(&saved))
                },
            )
        })
    }

    pub fn cash_accounts_update(
        &self,
        ctx: &Ctx,
        req: CashAccountUpdateRequest,
    ) -> AppResult<CashAccount> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .gl()
                .cash_account(req.id)?
                .ok_or_else(|| AppError::not_found("Cash account not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("cash account"));
            }
            let name = match &req.name {
                Some(n) => require_text("name", n, "Name")?,
                None => before.name.clone(),
            };
            let is_active = req.is_active.unwrap_or(before.is_active);
            tx.gl()
                .update_cash_account(req.id, &name, is_active, &at, actor.user_id)?;
            let after = tx
                .gl()
                .cash_account(req.id)?
                .ok_or_else(|| AppError::internal("cash account vanished"))?;
            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("is_active", &before.is_active, &after.is_active);
            if !diff.is_empty() {
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "cash_account.updated", "cash_account");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.gl_account_code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(cash_dto(&after))
        })
    }
}

fn field_error(field: &str, code: &str, message: &str) -> FieldError {
    FieldError {
        field: field.to_string(),
        line_no: None,
        code: code.to_string(),
        message: message.to_string(),
    }
}

fn posting_map_response(tx: &dyn Tx) -> AppResult<PostingMapResponse> {
    let entries = tx
        .gl()
        .posting_map()?
        .into_iter()
        .map(|r: PostingMapRow| PostingMapEntry {
            event_key: r.event_key,
            qualifier: r.qualifier,
            account_id: r.account_id,
            account_code: r.account_code,
            account_name: r.account_name,
        })
        .collect();
    let keys = gl::POSTING_KEYS
        .iter()
        .map(|k| PostingKeyInfo {
            key: k.key.to_string(),
            expected_type: k.expected.as_str().to_string(),
            bank_linked: k.bank_linked,
        })
        .collect();
    Ok(PostingMapResponse { entries, keys })
}

fn mapping_snapshot(rows: &[PostingMapRow]) -> Vec<String> {
    rows.iter()
        .map(|r| {
            format!(
                "{}[{}]={}",
                r.event_key,
                r.qualifier.clone().unwrap_or_default(),
                r.account_code
            )
        })
        .collect()
}
