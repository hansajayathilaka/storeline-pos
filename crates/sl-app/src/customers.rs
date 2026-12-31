//! F10 customer master: search, get, create, update, deactivate and card (F10-FR-004).

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{ChequeSearch, CustomerPatch, CustomerRow, Tx};
use crate::purchasing::money_text;
use serde_json::json;
use sl_contract::dto::{
    CardCheque, CardDocument, CardItem, Customer, CustomerCard, CustomerCreateRequest,
    CustomerCreateResponse, CustomerGroup, CustomerIdRequest, CustomerSearchRequest,
    CustomerSearchResponse, CustomerUpdateRequest, CustomerUpdateResponse, LedgerEntry, OpenItem,
    Warning,
};
use sl_contract::permissions::{
    CUSTOMERS_CREATE, CUSTOMERS_EDIT, RECEIVABLES_ADJUST, RECEIVABLES_RECEIPT,
};
use sl_domain::cheques::ChequeStatus;
use sl_domain::code::{BusinessCode, CodeKind};
use std::collections::BTreeMap;

const SEARCH_LIMIT: usize = 50;
const DUP_MOBILE: &str = "DUPLICATE_MOBILE";

fn group_code(g: CustomerGroup) -> &'static str {
    match g {
        CustomerGroup::Retail => "RETAIL",
        CustomerGroup::Mechanic => "MECHANIC",
        CustomerGroup::Trade => "TRADE",
        CustomerGroup::Other => "OTHER",
    }
}

fn group_from(code: &str) -> CustomerGroup {
    match code {
        "MECHANIC" => CustomerGroup::Mechanic,
        "TRADE" => CustomerGroup::Trade,
        "OTHER" => CustomerGroup::Other,
        _ => CustomerGroup::Retail,
    }
}

fn to_dto(c: &CustomerRow) -> Customer {
    Customer {
        id: c.id,
        code: c.code.clone(),
        name: c.name.clone(),
        address1: c.address1.clone(),
        address2: c.address2.clone(),
        address3: c.address3.clone(),
        city: c.city.clone(),
        contact_person: c.contact_person.clone(),
        mobile: c.mobile.clone(),
        phone: c.phone.clone(),
        email: c.email.clone(),
        nic_br_no: c.nic_br_no.clone(),
        group: group_from(&c.group),
        credit_limit: c.credit_limit,
        credit_days: c.credit_days,
        on_hold: c.on_hold,
        notes: c.notes.clone(),
        is_active: c.is_active,
        row_version: c.row_version,
        tax_status: c.tax_status.clone(),
        tax_no: c.tax_no.clone(),
    }
}

fn parse_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::Customer, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Customer code: {e}")))
}

fn dup_mobile(existing_id: i64) -> Warning {
    Warning {
        code: DUP_MOBILE.to_string(),
        key: DUP_MOBILE.to_string(),
        message: "Another customer already uses this mobile number".to_string(),
        details: BTreeMap::from([("existing_customer_id".to_string(), json!(existing_id))]),
    }
}

fn require_acknowledged(warnings: &[Warning], acknowledged: &[String]) -> AppResult<()> {
    let unack: Vec<&Warning> = warnings
        .iter()
        .filter(|w| !acknowledged.iter().any(|a| a == &w.key))
        .collect();
    if unack.is_empty() {
        Ok(())
    } else {
        Err(AppError::new(
            sl_contract::ErrorCode::Validation,
            "Please acknowledge the warnings",
        )
        .with_details(json!({ "warnings": unack })))
    }
}

/// Credit terms are a risk decision (F10): never negative, and only a user who
/// can edit customers sets them, not one who may only create a customer.
fn check_credit_terms(limit: Option<i64>, days: Option<i64>) -> AppResult<()> {
    if limit.is_some_and(|l| l < 0) {
        return Err(AppError::invalid(
            "credit_limit",
            "NEGATIVE",
            "The credit limit cannot be negative",
        ));
    }
    if days.is_some_and(|d| d < 0) {
        return Err(AppError::invalid(
            "credit_days",
            "NEGATIVE",
            "Credit days cannot be negative",
        ));
    }
    Ok(())
}

/// F10-FR-005: a customer with a balance (owed or in advance) or a cheque still held
/// (RECEIVED or PDC, F11-FR-001) cannot be deactivated.
fn check_can_deactivate(tx: &dyn Tx, customer_id: i64) -> AppResult<()> {
    let balance = tx.receivables().balance(customer_id)?;
    if balance != 0 {
        return Err(AppError::conflict(format!(
            "This customer has a balance of {} and cannot be deactivated",
            money_text(balance)
        ))
        .with_details(json!({ "reason": "HAS_BALANCE", "balance": balance })));
    }
    for status in [ChequeStatus::Received, ChequeStatus::Pdc] {
        let held = tx.cheques().search_cheques(&ChequeSearch {
            direction: Some("IN".to_string()),
            status: Some(status.as_str().to_string()),
            customer_id: Some(customer_id),
            limit: 1,
            ..ChequeSearch::default()
        })?;
        if let Some(cheque) = held.first() {
            return Err(AppError::conflict(format!(
                "Cheque {} of this customer is not deposited yet, so the customer cannot be deactivated",
                cheque.cheque_no
            ))
            .with_details(json!({ "reason": "HELD_CHEQUE", "cheque_id": cheque.id })));
        }
    }
    Ok(())
}

fn first_letter(name: &str) -> char {
    name.chars()
        .find(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_uppercase())
        .unwrap_or('C')
}

impl App {
    pub fn customers_search(
        &self,
        ctx: &Ctx,
        req: CustomerSearchRequest,
    ) -> AppResult<CustomerSearchResponse> {
        self.authorize(ctx, None)?;
        let query = req.query.as_deref().unwrap_or_default();
        let limit = req.limit.map_or(SEARCH_LIMIT, |l| l.clamp(1, 200) as usize);
        let group = req.group.map(group_code);
        let customers = self
            .read(|tx| {
                tx.customers()
                    .search(query, group, req.include_inactive.unwrap_or(false), limit)
            })?
            .iter()
            .map(to_dto)
            .collect();
        Ok(CustomerSearchResponse { customers })
    }

    pub fn customers_get(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<Customer> {
        self.authorize(ctx, None)?;
        let row = self
            .read(|tx| tx.customers().get(req.id))?
            .ok_or_else(|| AppError::not_found("Customer not found"))?;
        Ok(to_dto(&row))
    }

    /// F10-FR-001: the code is auto-derived from the name when empty.
    pub fn customers_create(
        &self,
        ctx: &Ctx,
        req: CustomerCreateRequest,
    ) -> AppResult<CustomerCreateResponse> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_CREATE))?;
        let name = require_text("name", &req.name, "Name")?;
        check_credit_terms(req.credit_limit, req.credit_days)?;
        let sets_terms = req.credit_limit.is_some_and(|l| l != 0)
            || req.credit_days.is_some_and(|d| d != 0)
            || req.on_hold == Some(true);
        if sets_terms && !actor.allows(CUSTOMERS_EDIT) {
            return Err(AppError::forbidden(
                "You do not have the permission `customers.edit` to set credit terms",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "customers_create",
                actor.user_id,
                &at,
                || {
                    let code = match req.code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                        Some(c) => parse_code(c)?,
                        None => tx.customers().next_code(first_letter(&name))?,
                    };
                    if tx.customers().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Customer code {code} is already used"
                        )));
                    }
                    let mobile = req
                        .mobile
                        .as_deref()
                        .map(|m| m.trim().to_string())
                        .filter(|m| !m.is_empty());
                    let mut warnings = Vec::new();
                    if let Some(m) = &mobile
                        && let Some(other) = tx.customers().mobile_owner(m)?
                    {
                        warnings.push(dup_mobile(other));
                    }
                    require_acknowledged(&warnings, &req.acknowledged_warnings)?;
                    let (tax_status, tax_no) = crate::tax::party_tax(
                        req.tax_status.as_deref().unwrap_or("UNREGISTERED"),
                        req.tax_no.as_deref(),
                    )?;

                    let row = CustomerRow {
                        id: 0,
                        code,
                        name: name.clone(),
                        address1: req.address1.clone(),
                        address2: req.address2.clone(),
                        address3: req.address3.clone(),
                        city: req.city.clone(),
                        contact_person: req.contact_person.clone(),
                        mobile,
                        phone: req.phone.clone(),
                        email: req.email.clone(),
                        nic_br_no: req.nic_br_no.clone(),
                        group: group_code(req.group.unwrap_or(CustomerGroup::Retail)).to_string(),
                        credit_limit: req.credit_limit.unwrap_or(0),
                        credit_days: req.credit_days,
                        on_hold: req.on_hold.unwrap_or(false),
                        notes: req.notes.clone(),
                        is_active: true,
                        row_version: 1,
                        tax_status: tax_status.to_string(),
                        tax_no: tax_no.clone(),
                    };
                    let id = tx.customers().insert(&row, &at, actor.user_id)?;
                    let mut diff = Diff::default();
                    diff.set("code", &row.code);
                    diff.set("name", &row.name);
                    diff.set("tax_status", &row.tax_status);
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "customer.created", "customer");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(row.code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    let saved = tx
                        .customers()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("new customer vanished"))?;
                    Ok(CustomerCreateResponse {
                        customer: to_dto(&saved),
                        warnings,
                    })
                },
            )
        })
    }

    pub fn customers_update(
        &self,
        ctx: &Ctx,
        req: CustomerUpdateRequest,
    ) -> AppResult<CustomerUpdateResponse> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        if let Some(n) = &req.name {
            require_text("name", n, "Name")?;
        }
        check_credit_terms(req.credit_limit, req.credit_days)?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("customer"));
            }
            if before.is_active && req.is_active == Some(false) {
                check_can_deactivate(tx, req.id)?;
            }
            let mobile = req.mobile.clone().or_else(|| before.mobile.clone());
            let mut warnings = Vec::new();
            if let Some(m) = mobile.as_deref().filter(|m| !m.is_empty())
                && let Some(other) = tx.customers().mobile_owner(m)?
                && other != req.id
            {
                warnings.push(dup_mobile(other));
            }
            require_acknowledged(&warnings, &req.acknowledged_warnings)?;
            let tax = crate::tax::party_tax_change(
                &before.tax_status,
                before.tax_no.as_deref(),
                req.tax_status.as_deref(),
                req.tax_no.as_deref(),
            )?;

            let patch = CustomerPatch {
                name: req.name.clone(),
                address1: req.address1.clone(),
                address2: req.address2.clone(),
                address3: req.address3.clone(),
                city: req.city.clone(),
                contact_person: req.contact_person.clone(),
                mobile: req.mobile.clone(),
                phone: req.phone.clone(),
                email: req.email.clone(),
                nic_br_no: req.nic_br_no.clone(),
                group: req.group.map(group_code).map(str::to_string),
                credit_limit: req.credit_limit,
                credit_days: req.credit_days,
                on_hold: req.on_hold,
                notes: req.notes.clone(),
                is_active: req.is_active,
                tax: tax.map(|(status, no)| (status.to_string(), no)),
            };
            tx.customers().update(req.id, &patch, &at, actor.user_id)?;
            let after = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("customer vanished"))?;

            let mut diff = Diff::default();
            diff.field("name", &before.name, &after.name);
            diff.field("address1", &before.address1, &after.address1);
            diff.field("address2", &before.address2, &after.address2);
            diff.field("address3", &before.address3, &after.address3);
            diff.field("city", &before.city, &after.city);
            diff.field(
                "contact_person",
                &before.contact_person,
                &after.contact_person,
            );
            diff.field("mobile", &before.mobile, &after.mobile);
            diff.field("phone", &before.phone, &after.phone);
            diff.field("email", &before.email, &after.email);
            diff.field("nic_br_no", &before.nic_br_no, &after.nic_br_no);
            diff.field("group", &before.group, &after.group);
            diff.field("credit_limit", &before.credit_limit, &after.credit_limit);
            diff.field("credit_days", &before.credit_days, &after.credit_days);
            diff.field("on_hold", &before.on_hold, &after.on_hold);
            diff.field("notes", &before.notes, &after.notes);
            diff.field("is_active", &before.is_active, &after.is_active);
            diff.field("tax_status", &before.tax_status, &after.tax_status);
            diff.field("tax_no", &before.tax_no, &after.tax_no);
            if !diff.is_empty() {
                let mut rec = self.audit_record(ctx, actor.user_id, "customer.updated", "customer");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(CustomerUpdateResponse {
                customer: to_dto(&after),
                warnings,
            })
        })
    }

    pub fn customers_deactivate(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<Customer> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            if before.is_active {
                check_can_deactivate(tx, req.id)?;
                tx.customers()
                    .set_active(req.id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec =
                    self.audit_record(ctx, actor.user_id, "customer.deactivated", "customer");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let row = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("customer vanished"))?;
            Ok(to_dto(&row))
        })
    }

    /// F10-FR-004 `customers_card`: the balance, overdue and credit available as at today,
    /// the open items, the ledger (its last 100 lines, with the running balance), the last
    /// invoice and receipt, the cheques held and the items bought. Needs `receivables.receipt`
    /// or `receivables.adjust`, the permissions of the receivables reads.
    pub fn customers_card(&self, ctx: &Ctx, req: CustomerIdRequest) -> AppResult<CustomerCard> {
        self.authorize_any(ctx, &[RECEIVABLES_RECEIPT, RECEIVABLES_ADJUST])?;
        let today = self.clock.now().colombo_date();
        let as_of = today.format();
        self.read(|tx| {
            let row = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            let balance = tx.receivables().balance(req.id)?;
            let mut open_items = Vec::new();
            let mut overdue = 0i64;
            for e in tx.receivables().customer_entries(req.id)? {
                if e.open_amount == 0 {
                    continue;
                }
                let item = crate::receivables::item_of(&e.entry, e.open_amount, &as_of)?;
                if item.overdue_days.is_some_and(|d| d > 0) {
                    overdue += e.open_amount;
                }
                open_items.push(open_item_of(&item));
            }
            let (_opening, lines) =
                crate::receivables::ledger_lines(tx, req.id, "0001-01-01", "9999-12-31")?;
            let skip = lines.len().saturating_sub(CARD_LEDGER_LINES);
            let ledger = lines
                .into_iter()
                .skip(skip)
                .map(|l| LedgerEntry {
                    id: l.entry_id,
                    description: ar_doc_text(&l.doc_type).to_string(),
                    business_date: l.business_date,
                    doc_no: l.doc_no,
                    debit: l.debit,
                    credit: l.credit,
                    balance: l.running_balance,
                })
                .collect();
            let mut cheques_held = Vec::new();
            let mut cheques_held_total = 0i64;
            let search = ChequeSearch {
                direction: Some("IN".to_string()),
                customer_id: Some(req.id),
                limit: CARD_CHEQUE_LIMIT,
                ..ChequeSearch::default()
            };
            for c in tx.cheques().search_cheques(&search)? {
                // Held: received, or post-dated and not yet deposited (F11-FR-001).
                if c.status == "RECEIVED" || c.status == "PDC" {
                    cheques_held_total += c.amount;
                    cheques_held.push(CardCheque {
                        id: c.id,
                        cheque_no: c.cheque_no,
                        bank_name: c.bank_name,
                        cheque_date: c.cheque_date,
                        amount: c.amount,
                        status: c.status,
                    });
                }
            }
            let items_bought = tx
                .receivables()
                .customer_items_bought(req.id, CARD_ITEMS)?
                .into_iter()
                .map(card_item_of)
                .collect();
            let credit_available = if row.credit_limit > 0 {
                (row.credit_limit - balance).max(0)
            } else {
                0
            };
            Ok(CustomerCard {
                customer: to_dto(&row),
                balance,
                overdue,
                credit_available,
                as_of,
                open_items,
                ledger,
                last_invoice: tx
                    .receivables()
                    .last_posted_invoice(req.id)?
                    .map(card_document_of),
                last_receipt: tx
                    .receivables()
                    .last_posted_receipt(req.id)?
                    .map(card_document_of),
                cheques_held,
                cheques_held_total,
                items_bought,
            })
        })
    }
}

/// Ledger lines a card shows (F10-FR-012): the most recent ones.
pub(crate) const CARD_LEDGER_LINES: usize = 100;
/// Items a card lists, most recent first.
pub(crate) const CARD_ITEMS: i64 = 20;
/// Cheques read to find the ones held.
const CARD_CHEQUE_LIMIT: i64 = 500;

/// A card's open item from the receivables item (F10-FR-011).
pub(crate) fn open_item_of(item: &sl_contract::dto::ArItem) -> OpenItem {
    OpenItem {
        id: item.entry_id,
        doc_no: item.doc_no.clone(),
        doc_date: item.business_date.clone(),
        due_date: item.due_date.clone(),
        original_amount: item.original_amount,
        open_amount: item.open_amount,
        status: match item.status {
            sl_contract::dto::ArItemStatus::Open => "OPEN",
            sl_contract::dto::ArItemStatus::PartlyPaid => "PARTLY_PAID",
            sl_contract::dto::ArItemStatus::Settled => "SETTLED",
        }
        .to_string(),
    }
}

/// The words a ledger line shows for a receivables entry type (F10-FR-012).
pub(crate) fn ar_doc_text(doc_type: &str) -> &'static str {
    match doc_type {
        "SALE" => "Invoice",
        "SALE_VOID" => "Invoice voided",
        "SALE_RETURN" => "Sales return",
        "RECEIPT" => "Receipt",
        "RECEIPT_VOID" => "Receipt reversed",
        "CHEQUE_RETURN" => "Cheque returned",
        "CHEQUE_REDEPOSIT" => "Cheque re-deposited",
        "OPENING" => "Opening balance",
        "OPENING_CREDIT" => "Opening credit",
        "COMMISSION_SETOFF" => "Commission set off",
        "COMMISSION_SETOFF_VOID" => "Commission set-off reversed",
        "CUSTOMER_CREDIT_NOTE" => "Credit note",
        "CUSTOMER_DEBIT_NOTE" => "Debit note",
        _ => "Entry",
    }
}

/// A card's document reference from a read row.
pub(crate) fn card_document_of(row: crate::ports::CardDocRow) -> CardDocument {
    CardDocument {
        id: row.id,
        number: row.number,
        business_date: row.business_date,
        total: row.total,
    }
}

/// A card's item from a read row.
pub(crate) fn card_item_of(row: crate::ports::CardItemRow) -> CardItem {
    CardItem {
        item_id: row.item_id,
        item_code: row.item_code,
        description: row.description,
        qty: row.qty,
        last_unit_price: row.last_unit_price,
        last_date: row.last_date,
        times: row.times,
    }
}

impl App {
    /// `customers_tax_status_set` (F17-FR-004): tax status and tax number. Needs `customers.edit`.
    pub fn customers_tax_status_set(
        &self,
        ctx: &Ctx,
        req: sl_contract::dto::PartyTaxStatusRequest,
    ) -> AppResult<Customer> {
        let actor = self.authorize(ctx, Some(CUSTOMERS_EDIT))?;
        let at = self.now_iso();
        let (status, tax_no) = crate::tax::party_tax(&req.tax_status, req.tax_no.as_deref())?;
        self.write(|tx| {
            let row = tx
                .customers()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Customer not found"))?;
            tx.customers()
                .set_tax_status(row.id, status, tax_no.as_deref(), &at, actor.user_id)?;
            let mut rec = self.audit_record(ctx, actor.user_id, "customer.tax_status", "customer");
            rec.entity_id = Some(row.id);
            rec.entity_code = Some(row.code.clone());
            rec.summary = Some(format!("tax status {status}"));
            tx.audit().insert(&rec)?;
            let updated = tx
                .customers()
                .get(row.id)?
                .ok_or_else(|| AppError::internal("customer missing after update"))?;
            Ok(to_dto(&updated))
        })
    }
}
