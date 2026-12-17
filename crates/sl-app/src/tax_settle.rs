//! F17 §8 tax settlement: `tax_settle` clears the tax control accounts (Dr Tax payable,
//! Cr Input tax, and the difference through a cash or bank account) in one transaction.
//!
//! The settlement is a system journal entry (`JE-`, source `TAX_SETTLEMENT`), so it may
//! use the tax control accounts that manual vouchers refuse (F16-BR-002). Every tax control
//! account (`control_kind = TAX`) is cleared to zero as of the business date. A later
//! settlement therefore only carries the tax posted since the previous one.

use crate::app::{App, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::gl_entries::{document_date, journal_dto, required_side, side_account};
use crate::ledger::{LineAccount, PostEntry, PostLine, post_entry};
use crate::ports::{AccountSums, Tx};
use sl_contract::dto::{
    JournalEntry, TaxSettleRequest, TaxSettlementPreview, TaxSettlementPreviewRequest,
};
use sl_contract::permissions::{GL_VIEW, GL_VOUCHER};
use sl_domain::date::DateYmd;
use sl_domain::money::Money;
use std::collections::HashMap;

/// One tax control account and its balance as of a date.
struct TaxBalance {
    account_id: i64,
    code: String,
    name: String,
    /// `true` for a liability (tax payable): `credit − debit`; `false` for an asset (input
    /// tax): `debit − credit`. Positive means the account has a balance to clear.
    liability: bool,
    balance: i64,
}

/// The tax control accounts with their balances up to and including `date`.
fn tax_balances(tx: &dyn Tx, date: &DateYmd) -> AppResult<Vec<TaxBalance>> {
    let sums: HashMap<i64, AccountSums> = tx
        .gl()
        .account_sums(None, Some(&date.format()))?
        .into_iter()
        .map(|s| (s.account_id, s))
        .collect();
    let mut out = Vec::new();
    for account in tx.gl().accounts(true, None)? {
        if account.control_kind.as_deref() != Some("TAX") {
            continue;
        }
        let (debit, credit) = sums
            .get(&account.id)
            .map_or((0, 0), |s| (s.debit, s.credit));
        let liability = match account.account_type.as_str() {
            "LIABILITY" => true,
            "ASSET" => false,
            _ => continue,
        };
        let balance = if liability {
            credit - debit
        } else {
            debit - credit
        };
        if balance == 0 {
            continue;
        }
        out.push(TaxBalance {
            account_id: account.id,
            code: account.code,
            name: account.name,
            liability,
            balance,
        });
    }
    Ok(out)
}

/// `(output payable, input recoverable)` from the balances.
fn totals(balances: &[TaxBalance]) -> (i64, i64) {
    balances.iter().fold((0, 0), |(out, inp), b| {
        if b.liability {
            (out + b.balance, inp)
        } else {
            (out, inp + b.balance)
        }
    })
}

impl App {
    /// `tax_settlement_preview` (F17 §8): the balances a settlement would clear. Writes nothing.
    pub fn tax_settlement_preview(
        &self,
        ctx: &Ctx,
        req: TaxSettlementPreviewRequest,
    ) -> AppResult<TaxSettlementPreview> {
        let actor = self.authorize(ctx, Some(GL_VIEW))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        self.read(|tx| {
            let balances = tax_balances(tx, &date)?;
            let (output, input) = totals(&balances);
            Ok(TaxSettlementPreview {
                business_date: date.format(),
                output_payable: output,
                input_recoverable: input,
                difference: output - input,
            })
        })
    }

    /// `tax_settle` (F17 §8): post the settlement entry. Refused when every tax account is
    /// already clear, or when a difference needs a cash or bank account that is missing.
    pub fn tax_settle(&self, ctx: &Ctx, req: TaxSettleRequest) -> AppResult<JournalEntry> {
        let actor = self.authorize(ctx, Some(GL_VOUCHER))?;
        let date = document_date(self, &actor, "business_date", req.business_date.as_deref())?;
        let at = self.now_iso();
        let narration_in = req
            .narration
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "tax_settle",
                actor.user_id,
                &at,
                || {
                    let balances = tax_balances(tx, &date)?;
                    if balances.is_empty() {
                        return Err(AppError::conflict(
                            "Nothing to settle: the tax accounts are already clear",
                        )
                        .with_details(serde_json::json!({ "reason": "NOTHING_TO_SETTLE" })));
                    }
                    let (output, input) = totals(&balances);
                    let difference = output - input;
                    // Both a cash and a bank account is refused by required_side.
                    let side = if difference == 0 {
                        None
                    } else {
                        Some(required_side(
                            req.cash_account_id,
                            req.bank_account_id,
                            "bank_account_id",
                        )?)
                    };

                    let mut lines = Vec::with_capacity(balances.len() + 1);
                    for b in &balances {
                        // Liability balance b > 0 is cleared by a debit; input asset r > 0 by a credit.
                        let line = match (b.liability, b.balance > 0) {
                            (true, true) => {
                                PostLine::debit(LineAccount::Id(b.account_id), Money(b.balance))
                            }
                            (true, false) => {
                                PostLine::credit(LineAccount::Id(b.account_id), Money(-b.balance))
                            }
                            (false, true) => {
                                PostLine::credit(LineAccount::Id(b.account_id), Money(b.balance))
                            }
                            (false, false) => {
                                PostLine::debit(LineAccount::Id(b.account_id), Money(-b.balance))
                            }
                        };
                        lines.push(line.described(format!("{} {}", b.code, b.name)));
                    }
                    if let Some(side) = side {
                        let bank_gl = side_account(tx, side)?;
                        // Pay the difference (output > input) from the bank, or receive a refund.
                        let line = if difference > 0 {
                            PostLine::credit(LineAccount::Id(bank_gl), Money(difference))
                        } else {
                            PostLine::debit(LineAccount::Id(bank_gl), Money(-difference))
                        };
                        lines.push(line.described("Tax settlement".to_string()));
                    }

                    let narration = narration_in
                        .clone()
                        .unwrap_or_else(|| format!("Tax settlement to {}", date.format()));
                    let posted = post_entry(
                        tx,
                        &PostEntry {
                            number_series: "JE",
                            business_date: date,
                            narration: narration.clone(),
                            source_type: "TAX_SETTLEMENT".to_string(),
                            source_id: None,
                            reversal_of_id: None,
                            lines,
                            user_id: actor.user_id,
                            at: at.clone(),
                        },
                    )?;
                    let entry = tx
                        .gl()
                        .entry(posted.entry_id)?
                        .ok_or_else(|| AppError::internal("settlement entry vanished"))?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "tax.settled", "tax_settlement");
                    rec.entity_id = Some(entry.id);
                    rec.entity_code = Some(entry.number.clone());
                    rec.summary = Some(format!(
                        "output {} input {} difference {}",
                        output, input, difference
                    ));
                    tx.audit().insert(&rec)?;
                    journal_dto(tx, &entry)
                },
            )
        })
    }
}
