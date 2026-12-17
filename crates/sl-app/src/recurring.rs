//! F16-FR-024 recurring voucher templates (rent, salaries).
//!
//! A template is a payment or receipt voucher that recurs monthly. `recurring_generate`
//! writes one DRAFT per due month (idempotent: a month has at most one draft, F16-BR-011).
//! Posting a draft records an ordinary voucher through the F16 voucher path, dated on the
//! due date, in the same transaction (CLAUDE.md rule 2); skipping a draft is final
//! (F16-BR-012). Templates are edited under `gl.accounts.manage`; generation and posting
//! use the voucher rights (`gl.voucher`) and the back-dating rule of F16 documents.

use crate::app::{App, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::ledger::{gl_error, parse_date};
use crate::ports::{
    RecurringInstanceRow, RecurringLineWrite, RecurringTemplateRow, RecurringTemplateWrite, Tx,
};
use sl_contract::dto::{
    GlVoucherLineInput, GlVoucherPostRequest, RecurringGenerateRequest, RecurringGenerateResponse,
    RecurringInstance, RecurringInstancesRequest, RecurringInstancesResponse, RecurringLine,
    RecurringPostRequest, RecurringSkipRequest, RecurringTemplate, RecurringTemplateCreateRequest,
    RecurringTemplateInput, RecurringTemplateUpdateRequest, RecurringTemplatesResponse,
};
use sl_contract::permissions::{GL_ACCOUNTS_MANAGE, GL_VIEW, GL_VOUCHER};
use sl_domain::date::DateYmd;
use sl_domain::gl::{self, PostingFlags};
use sl_domain::recurring::{self as rules, RecurringError, TemplateFacts};

const SKIP_REASON_MIN: usize = 3;
const SKIP_REASON_MAX: usize = 200;

/// A template checked and trimmed, ready to store.
struct Checked {
    code: String,
    name: String,
    kind: String,
    method: String,
    cash_account_id: Option<i64>,
    bank_account_id: Option<i64>,
    payee: Option<String>,
    day_of_month: i64,
    start_period: String,
    end_period: Option<String>,
    is_active: bool,
    lines: Vec<(i64, Option<String>, i64)>,
}

impl Checked {
    fn write(&self) -> RecurringTemplateWrite<'_> {
        RecurringTemplateWrite {
            code: &self.code,
            name: &self.name,
            kind: &self.kind,
            method: &self.method,
            cash_account_id: self.cash_account_id,
            bank_account_id: self.bank_account_id,
            payee: self.payee.as_deref(),
            day_of_month: self.day_of_month,
            start_period: &self.start_period,
            end_period: self.end_period.as_deref(),
            is_active: self.is_active,
        }
    }

    fn line_writes(&self) -> Vec<RecurringLineWrite<'_>> {
        self.lines
            .iter()
            .map(|(account_id, description, amount)| RecurringLineWrite {
                account_id: *account_id,
                description: description.as_deref(),
                amount: *amount,
            })
            .collect()
    }
}

/// The field and code a broken rule is reported under.
fn rule_problem(e: RecurringError) -> AppError {
    let (field, code) = match e {
        RecurringError::Code => ("code", "INVALID"),
        RecurringError::Name => ("name", "REQUIRED"),
        RecurringError::Payee => ("payee", "TOO_LONG"),
        RecurringError::Kind => ("kind", "INVALID"),
        RecurringError::Method | RecurringError::MethodAccount => ("method", "INVALID"),
        RecurringError::Day => ("day_of_month", "RANGE"),
        RecurringError::Period => ("start_period", "INVALID"),
        RecurringError::EndBeforeStart => ("end_period", "RANGE"),
        RecurringError::NoLines => ("lines", "REQUIRED"),
        RecurringError::Amount => ("lines", "AMOUNT"),
        RecurringError::Description => ("lines", "TOO_LONG"),
    };
    AppError::invalid(field, code, e.to_string())
}

/// Checks a template as entered: its rules, its accounts (a line must allow manual postings
/// and must not be the cash or bank account it pays from) and its code (unique, unless it
/// is the template being updated).
fn check(tx: &dyn Tx, input: &RecurringTemplateInput, own_id: Option<i64>) -> AppResult<Checked> {
    let code = input.code.trim().to_uppercase();
    let name = input.name.trim().to_string();
    let payee = input
        .payee
        .as_deref()
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(str::to_string);
    let lines: Vec<(i64, Option<String>, i64)> = input
        .lines
        .iter()
        .map(|l| {
            let description = l
                .description
                .as_deref()
                .map(str::trim)
                .filter(|d| !d.is_empty())
                .map(str::to_string);
            (l.account_id, description, l.amount)
        })
        .collect();
    let line_facts: Vec<(i64, Option<&str>)> =
        lines.iter().map(|(_, d, a)| (*a, d.as_deref())).collect();
    let (cash_account_id, bank_account_id) = match input.method.trim() {
        "CASH" => (input.cash_account_id, None),
        "BANK_TRANSFER" => (None, input.bank_account_id),
        _ => (None, None),
    };
    let start_period = input.start_period.trim().to_string();
    let end_period = input
        .end_period
        .as_deref()
        .map(str::trim)
        .filter(|e| !e.is_empty())
        .map(str::to_string);
    rules::validate_template(&TemplateFacts {
        code: &code,
        name: &name,
        kind: input.kind.trim(),
        method: input.method.trim(),
        has_cash_account: cash_account_id.is_some(),
        has_bank_account: bank_account_id.is_some(),
        payee: payee.as_deref(),
        day_of_month: input.day_of_month,
        start_period: &start_period,
        end_period: end_period.as_deref(),
        lines: &line_facts.iter().map(|(a, d)| (*a, *d)).collect::<Vec<_>>(),
    })
    .map_err(rule_problem)?;

    if let Some(existing) = tx.recurring().template_by_code(&code)?
        && Some(existing.id) != own_id
    {
        return Err(AppError::conflict(
            "A recurring template with this code already exists",
        ));
    }
    match input.method.trim() {
        "CASH" => {
            let id = cash_account_id.ok_or_else(|| {
                AppError::invalid("cash_account_id", "REQUIRED", "Choose the cash account")
            })?;
            let cash = tx.gl().cash_account(id)?.ok_or_else(|| {
                AppError::invalid("cash_account_id", "NOT_FOUND", "Cash account not found")
            })?;
            if !cash.is_active {
                return Err(AppError::invalid(
                    "cash_account_id",
                    "INACTIVE",
                    "The cash account is inactive",
                ));
            }
            check_lines(tx, &lines, cash.gl_account_id)?;
        }
        _ => {
            let id = bank_account_id.ok_or_else(|| {
                AppError::invalid("bank_account_id", "REQUIRED", "Choose the bank account")
            })?;
            let bank = tx.gl().bank_account(id)?.ok_or_else(|| {
                AppError::invalid("bank_account_id", "NOT_FOUND", "Bank account not found")
            })?;
            if !bank.is_active {
                return Err(AppError::invalid(
                    "bank_account_id",
                    "INACTIVE",
                    "The bank account is inactive",
                ));
            }
            check_lines(tx, &lines, bank.gl_account_id)?;
        }
    }

    Ok(Checked {
        code,
        name,
        kind: input.kind.trim().to_string(),
        method: input.method.trim().to_string(),
        cash_account_id,
        bank_account_id,
        payee,
        day_of_month: input.day_of_month,
        start_period,
        end_period,
        is_active: input.is_active,
        lines,
    })
}

/// Each line account must exist, be active, allow manual postings and not be the cash or
/// bank account the voucher pays from (F16-BR-002, `SAME_ACCOUNT`).
fn check_lines(tx: &dyn Tx, lines: &[(i64, Option<String>, i64)], paid_from: i64) -> AppResult<()> {
    for (i, (account_id, _, _)) in lines.iter().enumerate() {
        let account = tx.gl().account(*account_id)?.ok_or_else(|| {
            AppError::invalid(
                "lines",
                "NOT_FOUND",
                format!("Line {} has no account", i + 1),
            )
        })?;
        gl::manual_line_allowed(PostingFlags {
            is_control: account.is_control,
            allow_manual: account.allow_manual,
            is_active: account.is_active,
        })
        .map_err(gl_error)?;
        if account.id == paid_from {
            return Err(AppError::invalid(
                "lines",
                "SAME_ACCOUNT",
                "A line cannot use the cash or bank account the voucher pays from",
            ));
        }
    }
    Ok(())
}

fn template_dto(tx: &dyn Tx, row: RecurringTemplateRow) -> AppResult<RecurringTemplate> {
    let lines = tx.recurring().lines(row.id)?;
    let total = lines.iter().map(|l| l.amount).sum();
    Ok(RecurringTemplate {
        id: row.id,
        code: row.code,
        name: row.name,
        kind: row.kind,
        method: row.method,
        cash_account_id: row.cash_account_id,
        bank_account_id: row.bank_account_id,
        payee: row.payee,
        day_of_month: row.day_of_month,
        start_period: row.start_period,
        end_period: row.end_period,
        is_active: row.is_active,
        row_version: row.row_version,
        lines: lines
            .into_iter()
            .map(|l| RecurringLine {
                line_no: l.line_no,
                account_id: l.account_id,
                account_code: l.account_code,
                account_name: l.account_name,
                description: l.description,
                amount: l.amount,
            })
            .collect(),
        total,
    })
}

fn instance_dto(tx: &dyn Tx, row: RecurringInstanceRow) -> AppResult<RecurringInstance> {
    let total = tx
        .recurring()
        .lines(row.template_id)?
        .iter()
        .map(|l| l.amount)
        .sum();
    Ok(RecurringInstance {
        id: row.id,
        template_id: row.template_id,
        template_code: row.template_code,
        template_name: row.template_name,
        period: row.period,
        due_date: row.due_date,
        status: row.status,
        gl_voucher_id: row.gl_voucher_id,
        voucher_number: row.voucher_number,
        skip_reason: row.skip_reason,
        total,
    })
}

fn stored_instance(tx: &dyn Tx, id: i64) -> AppResult<RecurringInstance> {
    let row = tx
        .recurring()
        .instance(id)?
        .ok_or_else(|| AppError::not_found("Recurring voucher not found"))?;
    instance_dto(tx, row)
}

impl App {
    /// `recurring_templates_list` (F16-FR-024): every template with its lines and total.
    pub fn recurring_templates_list(
        &self,
        ctx: &Ctx,
        _req: sl_contract::common::Empty,
    ) -> AppResult<RecurringTemplatesResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        self.read(|tx| {
            let templates = tx
                .recurring()
                .templates()?
                .into_iter()
                .map(|t| template_dto(tx, t))
                .collect::<AppResult<Vec<_>>>()?;
            Ok(RecurringTemplatesResponse { templates })
        })
    }

    /// `recurring_template_create` (F16-FR-024). Owner-only (`gl.accounts.manage`).
    pub fn recurring_template_create(
        &self,
        ctx: &Ctx,
        req: RecurringTemplateCreateRequest,
    ) -> AppResult<RecurringTemplate> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        let key = require_text("client_request_id", &req.client_request_id, "request id")?;
        self.write(|tx| {
            idempotent(
                tx,
                &key,
                "recurring_template_create",
                actor.user_id,
                &at,
                || {
                    let checked = check(tx, &req.template, None)?;
                    let id =
                        tx.recurring()
                            .insert_template(&checked.write(), &at, actor.user_id)?;
                    tx.recurring().replace_lines(id, &checked.line_writes())?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "recurring_template.created",
                        "recurring_template",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(checked.code.clone());
                    tx.audit().insert(&rec)?;
                    let row = tx
                        .recurring()
                        .template(id)?
                        .ok_or_else(|| AppError::internal("new template vanished"))?;
                    template_dto(tx, row)
                },
            )
        })
    }

    /// `recurring_template_update` (F16-FR-024). A stale `row_version` is refused. Drafts
    /// that are not yet posted post with the lines the template has at that time.
    pub fn recurring_template_update(
        &self,
        ctx: &Ctx,
        req: RecurringTemplateUpdateRequest,
    ) -> AppResult<RecurringTemplate> {
        let actor = self.authorize(ctx, Some(GL_ACCOUNTS_MANAGE))?;
        let at = self.now_iso();
        self.write(|tx| {
            let current = tx
                .recurring()
                .template(req.id)?
                .ok_or_else(|| AppError::not_found("Recurring template not found"))?;
            if current.row_version != req.row_version {
                return Err(AppError::conflict(
                    "The template changed. Reload it and try again",
                ));
            }
            let checked = check(tx, &req.template, Some(req.id))?;
            tx.recurring()
                .update_template(req.id, &checked.write(), &at, actor.user_id)?;
            tx.recurring()
                .replace_lines(req.id, &checked.line_writes())?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "recurring_template.updated",
                "recurring_template",
            );
            rec.entity_id = Some(req.id);
            rec.entity_code = Some(checked.code.clone());
            tx.audit().insert(&rec)?;
            let row = tx
                .recurring()
                .template(req.id)?
                .ok_or_else(|| AppError::internal("updated template vanished"))?;
            template_dto(tx, row)
        })
    }

    /// `recurring_generate` (F16-BR-011): one DRAFT for each due month of each active
    /// template, up to `as_of`. Repeating the run creates nothing new.
    pub fn recurring_generate(
        &self,
        ctx: &Ctx,
        req: RecurringGenerateRequest,
    ) -> AppResult<RecurringGenerateResponse> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let as_of = parse_date("as_of", &req.as_of)?;
        let today = self.clock.now().colombo_date();
        if as_of.is_after(today) {
            return Err(AppError::invalid(
                "as_of",
                "FUTURE",
                "The run date cannot be in the future",
            ));
        }
        let at = self.now_iso();
        let key = require_text("client_request_id", &req.client_request_id, "request id")?;
        self.write(|tx| {
            idempotent(tx, &key, "recurring_generate", actor.user_id, &at, || {
                let mut created = 0i64;
                for t in tx.recurring().templates()?.iter().filter(|t| t.is_active) {
                    let Some(start) = rules::parse_period(&t.start_period) else {
                        continue;
                    };
                    let end = t.end_period.as_deref().and_then(rules::parse_period);
                    let Ok(day) = u8::try_from(t.day_of_month) else {
                        continue;
                    };
                    for (period, due) in rules::due_periods(start, end, day, as_of) {
                        if tx.recurring().insert_instance_if_absent(
                            t.id,
                            &period,
                            &due,
                            &at,
                            actor.user_id,
                        )? {
                            created += 1;
                        }
                    }
                }
                let drafts = tx
                    .recurring()
                    .instances(Some("DRAFT"), None)?
                    .into_iter()
                    .map(|r| instance_dto(tx, r))
                    .collect::<AppResult<Vec<_>>>()?;
                if created > 0 {
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "recurring_voucher.generated",
                        "recurring_voucher",
                    );
                    rec.summary = Some(format!("{created} draft(s) up to {}", as_of.format()));
                    tx.audit().insert(&rec)?;
                }
                Ok(RecurringGenerateResponse { created, drafts })
            })
        })
    }

    /// `recurring_instances_list` (F16-FR-024): due months, newest first.
    pub fn recurring_instances_list(
        &self,
        ctx: &Ctx,
        req: RecurringInstancesRequest,
    ) -> AppResult<RecurringInstancesResponse> {
        self.authorize(ctx, Some(GL_VIEW))?;
        if let Some(status) = req.status.as_deref()
            && !matches!(status, "DRAFT" | "POSTED" | "SKIPPED")
        {
            return Err(AppError::invalid(
                "status",
                "INVALID",
                "Status must be DRAFT, POSTED or SKIPPED",
            ));
        }
        self.read(|tx| {
            let instances = tx
                .recurring()
                .instances(req.status.as_deref(), req.template_id)?
                .into_iter()
                .map(|r| instance_dto(tx, r))
                .collect::<AppResult<Vec<_>>>()?;
            Ok(RecurringInstancesResponse { instances })
        })
    }

    /// `recurring_instance_post` (F16-FR-024): posts a draft as a voucher dated on its due
    /// date, through the F16 voucher path. The due date is a back-dated document, so it
    /// needs `documents.backdate`; a closed period refuses it with `PERIOD_CLOSED`.
    pub fn recurring_instance_post(
        &self,
        ctx: &Ctx,
        req: RecurringPostRequest,
    ) -> AppResult<RecurringInstance> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let at = self.now_iso();
        let key = require_text("client_request_id", &req.client_request_id, "request id")?;
        self.write(|tx| {
            idempotent(
                tx,
                &key,
                "recurring_instance_post",
                actor.user_id,
                &at,
                || {
                    let inst = tx
                        .recurring()
                        .instance(req.instance_id)?
                        .ok_or_else(|| AppError::not_found("Recurring voucher not found"))?;
                    if inst.status != "DRAFT" {
                        return Err(AppError::conflict(
                            "This recurring voucher is already posted or skipped",
                        ));
                    }
                    let template = tx
                        .recurring()
                        .template(inst.template_id)?
                        .ok_or_else(|| AppError::internal("draft has no template"))?;
                    let date: DateYmd =
                        document_date(self, &actor, "due_date", Some(&inst.due_date))?;
                    let lines = tx.recurring().lines(template.id)?;
                    let post = GlVoucherPostRequest {
                        client_request_id: format!("recurring-{}", inst.id),
                        kind: template.kind.clone(),
                        business_date: Some(date.format()),
                        method: Some(template.method.clone()),
                        cash_account_id: template.cash_account_id,
                        bank_account_id: template.bank_account_id,
                        to_cash_account_id: None,
                        to_bank_account_id: None,
                        payee: template.payee.clone(),
                        narration: Some(format!("{} {}", template.name, inst.period)),
                        lines: lines
                            .iter()
                            .map(|l| GlVoucherLineInput {
                                account_id: l.account_id,
                                description: l.description.clone(),
                                amount: l.amount,
                            })
                            .collect(),
                        amount: None,
                    };
                    let voucher = self.voucher_post_in(ctx, tx, &actor, &post, date, &at)?;
                    tx.recurring()
                        .mark_instance_posted(inst.id, voucher.id, &at, actor.user_id)?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "recurring_voucher.posted",
                        "recurring_voucher",
                    );
                    rec.entity_id = Some(inst.id);
                    rec.entity_code = Some(format!("{}-{}", template.code, inst.period));
                    rec.summary = Some(format!("voucher {}", voucher.number));
                    tx.audit().insert(&rec)?;
                    stored_instance(tx, inst.id)
                },
            )
        })
    }

    /// `recurring_instance_skip` (F16-BR-012): a draft that will not be posted, with a reason
    /// of 3 to 200 characters. A skipped month stays in the list and is final.
    pub fn recurring_instance_skip(
        &self,
        ctx: &Ctx,
        req: RecurringSkipRequest,
    ) -> AppResult<RecurringInstance> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let at = self.now_iso();
        let key = require_text("client_request_id", &req.client_request_id, "request id")?;
        let reason = req.reason.trim().to_string();
        let len = reason.chars().count();
        if !(SKIP_REASON_MIN..=SKIP_REASON_MAX).contains(&len) {
            return Err(AppError::invalid(
                "reason",
                "LENGTH",
                "Give a reason of 3 to 200 characters",
            ));
        }
        self.write(|tx| {
            idempotent(
                tx,
                &key,
                "recurring_instance_skip",
                actor.user_id,
                &at,
                || {
                    let inst = tx
                        .recurring()
                        .instance(req.instance_id)?
                        .ok_or_else(|| AppError::not_found("Recurring voucher not found"))?;
                    if inst.status != "DRAFT" {
                        return Err(AppError::conflict(
                            "This recurring voucher is already posted or skipped",
                        ));
                    }
                    tx.recurring()
                        .mark_instance_skipped(inst.id, &reason, &at, actor.user_id)?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "recurring_voucher.skipped",
                        "recurring_voucher",
                    );
                    rec.entity_id = Some(inst.id);
                    rec.entity_code = Some(format!("{}-{}", inst.template_code, inst.period));
                    rec.summary = Some(reason.clone());
                    tx.audit().insert(&rec)?;
                    stored_instance(tx, inst.id)
                },
            )
        })
    }
}
