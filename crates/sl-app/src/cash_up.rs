//! F06 cash-up (F06-FR-041): one user's count of the till for one business day. The
//! expected cash is recomputed from the books when the cash-up is posted. A difference
//! posts to Cash over/short after a supervisor approves it (`sales.cash_up.approve`);
//! a zero difference posts no journal and needs no approval. Posting is one transaction
//! (rule 2), and a repeated `client_request_id` returns the first result (rule 9).

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::inventory::{self, Source};
use crate::ledger::{self, LineAccount, PostLine, auto_narration};
use crate::ports::{NewCashUp, Tx};
use sl_contract::ErrorCode;
use sl_contract::dto::*;
use sl_contract::permissions::{
    DOCUMENTS_BACKDATE, REPORTS_SALES, SALES_CASH_UP_APPROVE, SALES_INVOICE_CREATE,
};
use sl_domain::cash_up::{self as rules, CashUpError, DifferencePosting};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;

/// The journal source type of a cash-up (`journal_entries.source_type`).
const SOURCE: &str = "CASH_UP";
const NOTE_MAX: usize = 200;

fn event(key: &str) -> LineAccount {
    LineAccount::Event {
        key: key.to_string(),
        qualifier: None,
    }
}

fn cash_up_error(e: CashUpError) -> AppError {
    let code = match e {
        CashUpError::UnknownDenomination(_) => "UNKNOWN_DENOMINATION",
        CashUpError::DuplicateDenomination => "DUPLICATE_DENOMINATION",
        CashUpError::NegativeCount => "NEGATIVE_COUNT",
        CashUpError::CountTooLarge => "COUNT_TOO_LARGE",
        CashUpError::Overflow => "OVERFLOW",
    };
    AppError::invalid("denominations", code, e.to_string())
}

fn parse_date(field: &str, text: &str) -> AppResult<DateYmd> {
    DateYmd::parse(text).map_err(|_| AppError::invalid(field, "INVALID_DATE", "Use YYYY-MM-DD"))
}

/// Denominations as stored and returned: largest value first, each listed once.
fn canonical(denominations: &[CashUpDenomination]) -> Vec<CashUpDenomination> {
    let mut out = denominations.to_vec();
    out.sort_by_key(|d| std::cmp::Reverse(d.value));
    out
}

/// F06-FR-041 dates: a cash-up is for today; a past day needs `documents.backdate`
/// (F06-BR-006); a future day is refused.
fn check_day(actor: &Actor, date: DateYmd, today: DateYmd) -> AppResult<()> {
    if date > today {
        return Err(AppError::invalid(
            "business_date",
            "FUTURE_DATE",
            "A cash-up cannot be for a future day",
        ));
    }
    if date < today && !actor.allows(DOCUMENTS_BACKDATE) {
        return Err(AppError::forbidden(
            "Cashing up a past day needs the back-dating permission (documents.backdate)",
        ));
    }
    Ok(())
}

/// A user may cash up their own day; another user's day needs `reports.sales`.
fn check_user(actor: &Actor, user_id: i64) -> AppResult<()> {
    if user_id != actor.user_id && !actor.allows(REPORTS_SALES) {
        return Err(AppError::forbidden(
            "Only a user with reports.sales can cash up another user's day",
        ));
    }
    Ok(())
}

/// Refuse a closed fiscal period (F16-FR-011) for a cash-up of that day.
fn require_open_period(tx: &dyn Tx, date: DateYmd, at: &str, by: i64) -> AppResult<()> {
    let period = ledger::period_for_date(tx, date, at, by)?;
    ledger::require_open(&period)
}

impl App {
    /// F06-FR-041 `cash_up_create`: the draft for a user's day, with the expected cash by
    /// the books and every denomination at zero to count.
    pub fn cash_up_create(&self, ctx: &Ctx, req: CashUpCreateRequest) -> AppResult<CashUpDraft> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let today = self.clock.now().colombo_date();
        let date = match req.business_date.as_deref() {
            Some(d) => parse_date("business_date", d)?,
            None => today,
        };
        check_day(&actor, date, today)?;
        let target = req.user_id.unwrap_or(actor.user_id);
        check_user(&actor, target)?;
        let date_s = date.format();
        self.read(|tx| {
            if tx.cash_ups().find(&date_s, target)?.is_some() {
                return Err(AppError::conflict("This user's day is already cashed up"));
            }
            if let Some(period) = tx.gl().period_for_date(&date_s)? {
                ledger::require_open(&period)?;
            }
            let user = tx
                .users()
                .get(target)?
                .ok_or_else(|| AppError::not_found("User not found"))?;
            let t = tx.sales().day_totals(&date_s, Some(target))?;
            Ok(CashUpDraft {
                business_date: date_s.clone(),
                user_id: target,
                user_name: user.full_name,
                expected_cash: rules::expected_cash(
                    t.cash_sales,
                    t.change_given,
                    t.cash_receipts,
                    t.cash_refunds,
                ),
                denominations: rules::CASH_DENOMINATIONS
                    .iter()
                    .map(|&value| CashUpDenomination { value, count: 0 })
                    .collect(),
                note: String::new(),
            })
        })
    }

    /// F06-FR-041 `cash_up_post`: records the count, and posts a difference to Cash
    /// over/short after approval. A repeated `client_request_id` returns the first result.
    pub fn cash_up_post(&self, ctx: &Ctx, req: CashUpPostRequest) -> AppResult<CashUp> {
        let actor = self.authorize(ctx, Some(SALES_INVOICE_CREATE))?;
        let at = self.now_iso();
        let today = self.clock.now().colombo_date();
        let draft = req.draft.clone();
        let date = parse_date("business_date", &draft.business_date)?;
        check_day(&actor, date, today)?;
        check_user(&actor, draft.user_id)?;
        let note = draft.note.trim().to_string();
        if note.chars().count() > NOTE_MAX {
            return Err(AppError::invalid(
                "note",
                "TOO_LONG",
                format!("A note may be at most {NOTE_MAX} characters"),
            ));
        }
        let lines: Vec<(i64, i64)> = draft
            .denominations
            .iter()
            .map(|d| (d.value, d.count))
            .collect();
        let counted = rules::counted_cash(&lines).map_err(cash_up_error)?;
        let denominations = canonical(&draft.denominations);
        let denominations_json = serde_json::to_string(&denominations)?;
        let client_request_id = req.client_request_id.trim().to_string();
        let date_s = date.format();

        self.write(|tx| {
            idempotent(
                tx,
                &client_request_id,
                "cash_up_post",
                actor.user_id,
                &at,
                || {
                    if tx.cash_ups().find(&date_s, draft.user_id)?.is_some() {
                        return Err(AppError::conflict(
                            "This user's day is already cashed up",
                        ));
                    }
                    require_open_period(tx, date, &at, actor.user_id)?;
                    let user = tx
                        .users()
                        .get(draft.user_id)?
                        .ok_or_else(|| AppError::not_found("User not found"))?;

                    // The books are read now, not at create time: a sale in between counts.
                    let t = tx.sales().day_totals(&date_s, Some(draft.user_id))?;
                    let expected = rules::expected_cash(
                        t.cash_sales,
                        t.change_given,
                        t.cash_receipts,
                        t.cash_refunds,
                    );
                    let difference = rules::difference(counted, expected);
                    let posting = rules::difference_posting(difference);

                    let grant = if posting == DifferencePosting::None {
                        None
                    } else {
                        let Some(token) = req.approval_token.as_deref() else {
                            return Err(AppError::new(
                                ErrorCode::ApprovalRequired,
                                "A cash difference needs a supervisor's approval",
                            )
                            .with_details(serde_json::json!({
                                "action": SALES_CASH_UP_APPROVE,
                                "difference": difference,
                                "expected": expected,
                                "counted": counted,
                            })));
                        };
                        Some(self.approval_consume(
                            tx,
                            token,
                            SALES_CASH_UP_APPROVE,
                            actor.user_id,
                            None,
                        )?)
                    };

                    let journal = match posting {
                        DifferencePosting::None => None,
                        DifferencePosting::Over(v) | DifferencePosting::Short(v) => {
                            // Over: Dr cash in hand, Cr cash over/short. Short: the reverse.
                            let (debit, credit) = match posting {
                                DifferencePosting::Over(_) => ("SALE.TENDER.CASH", "SALE.CASH_OVER_SHORT"),
                                _ => ("SALE.CASH_OVER_SHORT", "SALE.TENDER.CASH"),
                            };
                            let narration = auto_narration(
                                "Cash-up",
                                &format!("{date_s} {}", user.code),
                                Some(user.full_name.as_str()),
                            );
                            inventory::post_journal(
                                tx,
                                date,
                                narration,
                                Source {
                                    source_type: SOURCE,
                                    source_id: None,
                                    source_line_id: None,
                                },
                                vec![
                                    PostLine::debit(event(debit), Money(v)),
                                    PostLine::credit(event(credit), Money(v)),
                                ],
                                actor.user_id,
                                &at,
                            )?
                        }
                    };

                    let id = tx.cash_ups().insert(&NewCashUp {
                        business_date: &date_s,
                        user_id: draft.user_id,
                        expected_cash: expected,
                        counted_cash: counted,
                        difference,
                        denominations_json: &denominations_json,
                        note: (!note.is_empty()).then_some(note.as_str()),
                        approval_id: grant.as_ref().map(|g| g.approval_id),
                        approved_by: grant.as_ref().map(|g| g.approver_id),
                        journal_entry_id: journal.as_ref().map(|j| j.entry_id),
                        client_request_id: &client_request_id,
                        posted_at: &at,
                        posted_by: actor.user_id,
                    })?;

                    let approver = match grant.as_ref() {
                        Some(g) => tx.users().get(g.approver_id)?.map(|u| u.full_name),
                        None => None,
                    };
                    let mut rec = self.audit_record(ctx, actor.user_id, "cash_up.posted", "cash_up");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(format!("{date_s} {}", user.code));
                    rec.summary = Some(format!(
                        "Cash-up {date_s} {}: counted {counted}, expected {expected}, difference {difference}",
                        user.code
                    ));
                    tx.audit().insert(&rec)?;

                    Ok(CashUp {
                        business_date: date_s.clone(),
                        user_id: draft.user_id,
                        user_name: user.full_name.clone(),
                        expected_cash: expected,
                        denominations: denominations.clone(),
                        note: note.clone(),
                        counted_cash: counted,
                        difference,
                        approved_by: approver,
                        posted_at: at.clone(),
                        client_request_id: client_request_id.clone(),
                    })
                },
            )
        })
    }
}
