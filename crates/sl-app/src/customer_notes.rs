//! F10 customer credit and debit notes (F10-FR-030) and the bulk write-off of small balances
//! (F10-FR-031).
//!
//! A note is one business event in one transaction (posting-rules): the number (`CN-`/`DN-`),
//! the header and lines, the ledger item (`CUSTOMER_CREDIT_NOTE` reduces what the customer
//! owes, `CUSTOMER_DEBIT_NOTE` increases it and carries a due date), the allocations of a
//! credit note to the invoices it names, the journal and the audit row.
//!
//! Journal (F10 §8): a credit note debits its line accounts and credits receivables
//! (`CUSTOMER_NOTE.AR`); a debit note debits receivables and credits its line accounts. A
//! write-off is a credit note whose single line is Bad debts (`BAD_DEBT`), allocated to the
//! oldest open invoices of the customer.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory;
use crate::ledger::{LineAccount, PostLine, auto_narration};
use crate::number_series::allocate_number;
use crate::ports::{
    CustomerNoteRow, NewArAllocation, NewArEntry, NewCustomerNote, NewCustomerNoteLine, Tx,
};
use sl_contract::dto::{
    ArWriteOffRequest, ArWriteOffResponse, ArWriteOffRow, CustomerNoteDetail, CustomerNoteKind,
    CustomerNoteLineDetail, CustomerNotePostRequest, CustomerNotePostResponse,
};
use sl_contract::permissions::{RECEIVABLES_ADJUST, RECEIVABLES_WRITE_OFF};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use sl_domain::receivables;
use std::collections::BTreeSet;

/// Audit entity type of a customer note.
const NOTE_ENTITY: &str = "CUSTOMER_NOTE";
/// The line text of a write-off note.
const WRITE_OFF_TEXT: &str = "Write-off of a small balance";
/// The longest reason a note takes.
const REASON_MAX: usize = 200;

fn invalid(field: &str, code: &str, message: &str) -> AppError {
    AppError::invalid(field, code, message)
}

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}

/// The side of the note, as stored and as posted.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    Credit,
    Debit,
}

impl Kind {
    fn text(self) -> &'static str {
        match self {
            Self::Credit => "CREDIT",
            Self::Debit => "DEBIT",
        }
    }

    fn series(self) -> &'static str {
        match self {
            Self::Credit => "CN",
            Self::Debit => "DN",
        }
    }

    fn ledger_type(self) -> &'static str {
        match self {
            Self::Credit => "CUSTOMER_CREDIT_NOTE",
            Self::Debit => "CUSTOMER_DEBIT_NOTE",
        }
    }

    fn title(self) -> &'static str {
        match self {
            Self::Credit => "Customer credit note",
            Self::Debit => "Customer debit note",
        }
    }
}

fn kind_of(k: CustomerNoteKind) -> Kind {
    match k {
        CustomerNoteKind::Credit => Kind::Credit,
        CustomerNoteKind::Debit => Kind::Debit,
    }
}

/// A line after the checks: its account and, on a credit note, the invoice it settles.
#[derive(Debug, Clone)]
struct Line {
    debit_entry_id: Option<i64>,
    description: String,
    gl_account_id: i64,
    amount: i64,
}

/// A note ready to post: checked by [`check_manual`] or built by the write-off.
#[derive(Debug, Clone)]
struct NoteSpec {
    kind: Kind,
    /// MANUAL, or WRITE_OFF.
    source: &'static str,
    reason: String,
    customer_id: i64,
    customer_name: String,
    credit_days: Option<i64>,
    lines: Vec<Line>,
    /// Invoices (debit items) the credit note is allocated to: `(debit item, amount)`.
    allocations: Vec<(i64, i64)>,
    /// Idempotency key of the note's row (unique per note).
    client_request_id: String,
}

fn reason_text(raw: &str) -> AppResult<String> {
    let reason = raw.trim().to_string();
    if reason.is_empty() || reason.chars().count() > REASON_MAX {
        return Err(invalid(
            "reason",
            "REQUIRED",
            "Give a reason of up to 200 characters",
        ));
    }
    Ok(reason)
}

/// The account a line posts to. A credit note line defaults to Discount allowed; a debit
/// note line needs its account (F10-FR-030).
fn line_account(tx: &dyn Tx, kind: Kind, gl: Option<i64>) -> AppResult<i64> {
    match (gl, kind) {
        (Some(id), _) => {
            tx.gl()
                .account(id)?
                .filter(|a| a.is_active && !a.is_control)
                .ok_or_else(|| {
                    invalid(
                        "lines",
                        "ACCOUNT",
                        "Each line needs an active, non-control account",
                    )
                })?;
            Ok(id)
        }
        (None, Kind::Credit) => tx
            .gl()
            .posting_account("DISCOUNT.ALLOWED", None)?
            .ok_or_else(|| {
                invalid(
                    "lines",
                    "NO_ACCOUNT",
                    "Choose the account for the note line: no Discount allowed account is mapped",
                )
            }),
        (None, Kind::Debit) => Err(invalid(
            "lines",
            "REQUIRED",
            "A debit note line needs a GL account",
        )),
    }
}

/// Check a manual note (F10-FR-030): the reason, the customer, the lines and the invoices
/// the lines settle. Nothing is written.
fn check_manual(tx: &dyn Tx, req: &CustomerNotePostRequest) -> AppResult<NoteSpec> {
    let kind = kind_of(req.kind);
    let reason = reason_text(&req.reason)?;
    let customer = tx
        .customers()
        .get(req.customer_id)?
        .ok_or_else(|| AppError::not_found("Customer not found"))?;
    if !customer.is_active {
        return Err(invalid(
            "customer_id",
            "CUSTOMER_INACTIVE",
            "This customer is inactive",
        ));
    }
    if req.lines.is_empty() {
        return Err(invalid(
            "lines",
            "REQUIRED",
            "A note needs at least one line",
        ));
    }
    let mut lines = Vec::new();
    let mut allocations = Vec::new();
    // Amounts already claimed on each invoice by earlier lines of this note.
    let mut claimed: std::collections::BTreeMap<i64, i64> = std::collections::BTreeMap::new();
    for l in &req.lines {
        let description = l.description.trim().to_string();
        if description.is_empty() {
            return Err(invalid(
                "lines",
                "REQUIRED",
                "Every line needs a description",
            ));
        }
        if l.amount <= 0 {
            return Err(invalid(
                "lines",
                "NOT_POSITIVE",
                "A line amount must be positive",
            ));
        }
        let gl_account_id = line_account(tx, kind, l.gl_account_id)?;
        let debit_entry_id = match (kind, l.debit_entry_id) {
            (_, None) => None,
            (Kind::Debit, Some(_)) => {
                return Err(invalid(
                    "lines",
                    "NOT_CREDIT",
                    "Only a credit note settles an invoice",
                ));
            }
            (Kind::Credit, Some(entry)) => {
                let item = tx
                    .receivables()
                    .entry(entry)?
                    .filter(|e| e.customer_id == customer.id && e.amount > 0)
                    .ok_or_else(|| {
                        invalid(
                            "lines",
                            "NOT_OWED",
                            "A credit note line settles an invoice of this customer",
                        )
                    })?;
                let open = item.amount - tx.receivables().allocated_on(item.id)?;
                let total = claimed.get(&item.id).copied().unwrap_or(0) + l.amount;
                if total > open {
                    return Err(invalid(
                        "lines",
                        "EXCEEDS_OPEN",
                        "A credit note cannot exceed the invoice's open amount",
                    ));
                }
                claimed.insert(item.id, total);
                allocations.push((item.id, l.amount));
                Some(item.id)
            }
        };
        lines.push(Line {
            debit_entry_id,
            description,
            gl_account_id,
            amount: l.amount,
        });
    }
    Ok(NoteSpec {
        kind,
        source: "MANUAL",
        reason,
        customer_id: customer.id,
        customer_name: customer.name,
        credit_days: customer.credit_days,
        lines,
        allocations,
        client_request_id: req.client_request_id.clone(),
    })
}

/// Post a note in the caller's transaction: number, header, lines, ledger item,
/// allocations, journal, header links, audit and the commission sync (F15-FR-024).
/// Returns the note id.
fn post_note(
    app: &App,
    tx: &dyn Tx,
    ctx: &Ctx,
    actor: &Actor,
    spec: &NoteSpec,
    date: DateYmd,
    at: &str,
) -> AppResult<i64> {
    let total = spec
        .lines
        .iter()
        .try_fold(0i64, |acc, l| acc.checked_add(l.amount))
        .ok_or_else(|| invalid("lines", "OVERFLOW", "The note is too large"))?;
    let number = allocate_number(tx, spec.kind.series(), date.to_time().year())?;
    let date_text = date.format();
    let note_id = tx.receivables().insert_customer_note(&NewCustomerNote {
        number: &number,
        kind: spec.kind.text(),
        source: spec.source,
        business_date: &date_text,
        customer_id: spec.customer_id,
        customer_name: &spec.customer_name,
        reason: &spec.reason,
        total,
        client_request_id: &spec.client_request_id,
        at,
        by: actor.user_id,
    })?;
    for (i, l) in spec.lines.iter().enumerate() {
        tx.receivables().insert_customer_note_line(
            note_id,
            &NewCustomerNoteLine {
                line_no: i as i64 + 1,
                debit_entry_id: l.debit_entry_id,
                description: &l.description,
                gl_account_id: l.gl_account_id,
                amount: l.amount,
            },
        )?;
    }

    // The ledger item: a credit reduces the balance, a debit carries its due date (F10-BR-002).
    let (amount, due) = match spec.kind {
        Kind::Credit => (-total, None),
        Kind::Debit => {
            let days = match spec.credit_days {
                Some(d) => d,
                None => default_credit_days(tx)?,
            };
            let due = receivables::due_date(date, days)
                .ok_or_else(|| AppError::internal("due date out of range"))?;
            (total, Some(due.format()))
        }
    };
    let entry = tx.receivables().insert_entry(&NewArEntry {
        customer_id: spec.customer_id,
        business_date: &date_text,
        due_date: due.as_deref(),
        doc_type: spec.kind.ledger_type(),
        doc_id: note_id,
        doc_no: &number,
        amount,
        at,
        by: actor.user_id,
    })?;
    for (debit, amount) in &spec.allocations {
        tx.receivables().insert_allocation(&NewArAllocation {
            debit_entry_id: *debit,
            credit_entry_id: entry,
            amount: *amount,
            discount_amount: 0,
            source_type: "CUSTOMER_NOTE",
            source_id: note_id,
            business_date: &date_text,
            at,
            by: actor.user_id,
        })?;
    }

    // The journal: Dr the lines and Cr receivables for a credit note; the reverse for a debit.
    let mut lines = Vec::new();
    let mut control = match spec.kind {
        Kind::Credit => PostLine::credit(event("CUSTOMER_NOTE.AR"), Money(total)),
        Kind::Debit => PostLine::debit(event("CUSTOMER_NOTE.AR"), Money(total)),
    };
    control.party = Some(("CUSTOMER".to_string(), spec.customer_id));
    match spec.kind {
        Kind::Credit => {
            for l in &spec.lines {
                lines.push(
                    PostLine::debit(LineAccount::Id(l.gl_account_id), Money(l.amount))
                        .described(l.description.clone()),
                );
            }
            lines.push(control);
        }
        Kind::Debit => {
            lines.push(control);
            for l in &spec.lines {
                lines.push(
                    PostLine::credit(LineAccount::Id(l.gl_account_id), Money(l.amount))
                        .described(l.description.clone()),
                );
            }
        }
    }
    let narration = auto_narration(
        spec.kind.title(),
        &number,
        Some(spec.customer_name.as_str()),
    );
    let journal = inventory::post_journal(
        tx,
        date,
        narration,
        inventory::Source {
            source_type: "CUSTOMER_NOTE",
            source_id: Some(note_id),
            source_line_id: None,
        },
        lines,
        actor.user_id,
        at,
    )?
    .ok_or_else(|| AppError::internal("a customer note must post a journal"))?;

    let mut header: CustomerNoteRow = tx
        .receivables()
        .customer_note(note_id)?
        .ok_or_else(|| AppError::internal("customer note not found"))?;
    header.ar_entry_id = Some(entry);
    header.journal_entry_id = Some(journal.entry_id);
    tx.receivables().save_customer_note(&header)?;

    let action = if spec.source == "WRITE_OFF" {
        "customer_note.write_off"
    } else {
        "customer_note.posted"
    };
    let mut rec = app.audit_record(ctx, actor.user_id, action, NOTE_ENTITY);
    rec.entity_id = Some(note_id);
    rec.entity_code = Some(number.clone());
    rec.summary = Some(format!(
        "Posted {number}: {total} cents for {}",
        spec.customer_name
    ));
    tx.audit().insert(&rec)?;

    // F15-FR-024: a credit that settles an invoice can make a commission payable.
    crate::commission::sync_customer(tx, spec.customer_id)?;
    Ok(note_id)
}

/// The note as read back: header, lines with their invoice numbers, the allocated part and
/// the journal number.
fn note_detail(tx: &dyn Tx, note_id: i64) -> AppResult<CustomerNoteDetail> {
    let n = tx
        .receivables()
        .customer_note(note_id)?
        .ok_or_else(|| AppError::internal("customer note not found"))?;
    let lines = tx
        .receivables()
        .customer_note_lines(note_id)?
        .into_iter()
        .map(|l| CustomerNoteLineDetail {
            line_no: l.line_no,
            debit_entry_id: l.debit_entry_id,
            doc_no: l.doc_no,
            description: l.description,
            gl_account_id: l.gl_account_id,
            gl_account_code: l.gl_account_code,
            amount: l.amount,
        })
        .collect();
    let journal_number = crate::payables::journal_number(tx, n.journal_entry_id)?;
    Ok(CustomerNoteDetail {
        id: n.id,
        number: n.number.clone(),
        kind: n.kind.clone(),
        source: n.source.clone(),
        business_date: n.business_date.clone(),
        customer_id: n.customer_id,
        customer_name: n.customer_name.clone(),
        reason: n.reason.clone(),
        total: n.total,
        allocated_total: tx.receivables().customer_note_allocated(note_id)?,
        lines,
        journal_number,
    })
}

impl App {
    /// F10-FR-030 `customer_note_post`: a customer credit note (CN-, reduces what the customer
    /// owes, may settle the invoices its lines name) or debit note (DN-, increases it).
    /// Needs `receivables.adjust`.
    pub fn customer_note_post(
        &self,
        ctx: &Ctx,
        req: CustomerNotePostRequest,
    ) -> AppResult<CustomerNotePostResponse> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_ADJUST))?;
        let at = self.now_iso();
        let key = req.client_request_id.clone();
        self.write(|tx| {
            idempotent(tx, &key, "customer_note_post", actor.user_id, &at, || {
                let date =
                    document_date(self, &actor, "business_date", req.business_date.as_deref())?;
                let spec = check_manual(tx, &req)?;
                let id = post_note(self, tx, ctx, &actor, &spec, date, &at)?;
                Ok(CustomerNotePostResponse {
                    note: note_detail(tx, id)?,
                })
            })
        })
    }

    /// F10-FR-031 `ar_write_off`: write off each customer's balance when it is above zero and
    /// at most `threshold` (the customers named, or all of them). One credit note (CN-,
    /// source WRITE_OFF, line Bad debts) per customer, allocated to the oldest open invoices.
    /// `dry_run` returns the same rows and posts nothing. Needs `receivables.write_off`.
    pub fn ar_write_off(&self, ctx: &Ctx, req: ArWriteOffRequest) -> AppResult<ArWriteOffResponse> {
        let actor = self.authorize(ctx, Some(RECEIVABLES_WRITE_OFF))?;
        if req.threshold < 0 {
            return Err(invalid(
                "threshold",
                "NEGATIVE",
                "The threshold cannot be negative",
            ));
        }
        let reason = reason_text(&req.reason)?;
        let at = self.now_iso();
        if req.dry_run {
            let date = match req.business_date.as_deref() {
                Some(d) => crate::receivables::stored_date("business_date", d)?,
                None => self.clock.now().colombo_date(),
            };
            return self.read(|tx| {
                let plan = write_off_plan(tx, &req.customer_ids, req.threshold)?;
                Ok(ArWriteOffResponse {
                    business_date: date.format(),
                    threshold: req.threshold,
                    posted: false,
                    total: plan.iter().map(|p| p.row.amount).sum(),
                    rows: plan.into_iter().map(|p| p.row).collect(),
                })
            });
        }
        let key = req.client_request_id.clone();
        self.write(|tx| {
            idempotent(tx, &key, "ar_write_off", actor.user_id, &at, || {
                let date =
                    document_date(self, &actor, "business_date", req.business_date.as_deref())?;
                let plan = write_off_plan(tx, &req.customer_ids, req.threshold)?;
                let key = req.client_request_id.clone();
                let mut rows = Vec::new();
                for p in plan {
                    let spec = NoteSpec {
                        kind: Kind::Credit,
                        source: "WRITE_OFF",
                        reason: reason.clone(),
                        customer_id: p.customer_id,
                        customer_name: p.customer_name.clone(),
                        credit_days: None,
                        lines: vec![Line {
                            debit_entry_id: None,
                            description: WRITE_OFF_TEXT.to_string(),
                            gl_account_id: p.bad_debt_account,
                            amount: p.row.amount,
                        }],
                        allocations: p.allocations,
                        client_request_id: format!("{key}:{}", p.customer_id),
                    };
                    let id = post_note(self, tx, ctx, &actor, &spec, date, &at)?;
                    let number = tx
                        .receivables()
                        .customer_note(id)?
                        .map(|n| n.number)
                        .ok_or_else(|| AppError::internal("write-off note not found"))?;
                    let mut row = p.row;
                    row.note_number = Some(number);
                    rows.push(row);
                }
                let total = rows.iter().map(|r| r.amount).sum();
                let mut rec = self.audit_record(ctx, actor.user_id, "ar.write_off", "customer");
                rec.summary = Some(format!(
                    "Wrote off {} customer balances up to {} cents, total {total} cents",
                    rows.len(),
                    req.threshold
                ));
                tx.audit().insert(&rec)?;
                Ok(ArWriteOffResponse {
                    business_date: date.format(),
                    threshold: req.threshold,
                    posted: true,
                    total,
                    rows,
                })
            })
        })
    }
}

/// `credit.default_days` (F02): the due-date days of a customer without credit days (F10-BR-002).
fn default_credit_days(tx: &dyn Tx) -> AppResult<i64> {
    let overrides = tx.settings().overrides()?;
    let values = crate::settings::current_values(&overrides);
    Ok(values
        .get("credit.default_days")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(30))
}

/// One customer a write-off would post: the row, the account and the invoices to allocate.
struct PlannedWriteOff {
    customer_id: i64,
    customer_name: String,
    bad_debt_account: i64,
    allocations: Vec<(i64, i64)>,
    row: ArWriteOffRow,
}

/// The customers whose balance is above zero and at most `threshold` (F10-FR-031), each with
/// the oldest open invoices its balance settles. Customers named but not eligible are left out.
fn write_off_plan(
    tx: &dyn Tx,
    customer_ids: &[i64],
    threshold: i64,
) -> AppResult<Vec<PlannedWriteOff>> {
    let ids: BTreeSet<i64> = if customer_ids.is_empty() {
        tx.receivables()
            .customers_with_entries()?
            .into_iter()
            .collect()
    } else {
        customer_ids.iter().copied().collect()
    };
    if ids.is_empty() {
        return Ok(Vec::new());
    }
    let bad_debt_account = tx
        .gl()
        .posting_account("BAD_DEBT", None)?
        .ok_or_else(|| invalid("gl", "NO_ACCOUNT", "No Bad debts account is mapped"))?;
    let mut out = Vec::new();
    for id in ids {
        let Some(customer) = tx.customers().get(id)? else {
            continue;
        };
        let balance = tx.receivables().balance(id)?;
        if balance <= 0 || balance > threshold {
            continue;
        }
        let pairs: Vec<(i64, i64)> = tx
            .receivables()
            .customer_entries(id)?
            .into_iter()
            .filter(|o| o.entry.amount > 0 && o.open_amount > 0)
            .map(|o| (o.entry.id, o.open_amount))
            .collect();
        let (took, left) = receivables::auto_allocate(&pairs, balance);
        if left != 0 {
            return Err(AppError::internal(
                "a balance is not covered by its open invoices",
            ));
        }
        out.push(PlannedWriteOff {
            customer_id: customer.id,
            customer_name: customer.name.clone(),
            bad_debt_account,
            allocations: took,
            row: ArWriteOffRow {
                customer_id: customer.id,
                customer_code: customer.code,
                customer_name: customer.name,
                balance,
                amount: balance,
                note_number: None,
            },
        });
    }
    Ok(out)
}
