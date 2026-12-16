//! F05 stock counts (F05-FR-020..025): create with a scope snapshot, enter the
//! counted quantities, preview the variance, post the count and cancel it.
//!
//! Posting sets each counted item's quantity to the count. The movement is the
//! difference between the counted and the on-hand quantity at posting time
//! (F05-BR-005): a gain is a `COUNT_GAIN` (or `OPENING` in an opening count), a
//! loss a `COUNT_LOSS` issued FIFO. A count never takes stock below zero, so the
//! negative-stock gate does not apply to it.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::error::{AppError, AppResult};
use crate::gl_entries::document_date;
use crate::inventory::{self, Issue, NegativeGate, Receipt, Source, movement_lines, post_journal};
use crate::ledger;
use crate::number_series::allocate_number;
use crate::ports::{CountLineRow, CountRow, CountScopeFilter, NewCount, NewCountLine, Tx};
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CountLine, CountMode, CountScope, CountStatus, StockCount, StockCountAddLinesRequest,
    StockCountCreateRequest, StockCountDetail, StockCountIdRequest, StockCountListRequest,
    StockCountListResponse, StockCountPostRequest, StockCountPostResponse, StockCountScanRequest,
    StockCountVariance, UncountedMode, VarianceRow,
};
use sl_contract::permissions::{
    ITEMS_VIEW_COST, STOCK_ADJUST_APPROVE, STOCK_COUNT, STOCK_OPENING_APPROVE, STOCK_VIEW,
};
use sl_domain::date::DateYmd;
use sl_domain::fifo::{self, Layer};
use sl_domain::money::Money;
use sl_domain::qty::Qty;
use sl_domain::stock::{self, MovementKind};

/// One quantity entered against an item (`add_lines` or `scan`).
struct CountEntry<'a> {
    item_id: i64,
    /// Absolute counted quantity, or the quantity to add when `increment`.
    counted_qty: i64,
    unit_cost: Option<i64>,
    note: Option<&'a str>,
    approval_token: Option<&'a str>,
    increment: bool,
}

fn mode_str(mode: CountMode) -> &'static str {
    match mode {
        CountMode::Normal => "NORMAL",
        CountMode::Opening => "OPENING",
    }
}

fn parse_mode(s: &str) -> AppResult<CountMode> {
    match s {
        "NORMAL" => Ok(CountMode::Normal),
        "OPENING" => Ok(CountMode::Opening),
        other => Err(AppError::internal(format!("unknown count mode {other}"))),
    }
}

fn parse_status(s: &str) -> AppResult<CountStatus> {
    match s {
        "DRAFT" => Ok(CountStatus::Draft),
        "COUNTING" => Ok(CountStatus::Counting),
        "POSTED" => Ok(CountStatus::Posted),
        "CANCELLED" => Ok(CountStatus::Cancelled),
        other => Err(AppError::internal(format!("unknown count status {other}"))),
    }
}

fn filter_of(scope: &CountScope) -> CountScopeFilter {
    CountScopeFilter {
        category_id: scope.category_id,
        make_id: scope.make_id,
        supplier_id: scope.supplier_id,
        bin_from: scope.bin_from.clone(),
        bin_to: scope.bin_to.clone(),
        item_ids: scope.item_ids.clone(),
    }
}

fn not_found() -> AppError {
    AppError::not_found("Stock count not found")
}

/// Load a count that can still change (DRAFT or COUNTING).
fn open_count(tx: &dyn Tx, count_id: i64) -> AppResult<CountRow> {
    let row = tx.stock_docs().count(count_id)?.ok_or_else(not_found)?;
    if row.status == "DRAFT" || row.status == "COUNTING" {
        Ok(row)
    } else {
        Err(AppError::conflict(
            "This count is posted or cancelled and can no longer change",
        ))
    }
}

/// Snapshot the scoped items as count lines, in bin order then code.
/// Only active stock items are counted (F05-BR-002).
fn snapshot_lines(
    tx: &dyn Tx,
    count_id: i64,
    mode: CountMode,
    scope: &CountScope,
) -> AppResult<()> {
    let mut rows = Vec::new();
    for s in tx.stock().scope_items(&filter_of(scope))? {
        let Some(item) = tx.items().get(s.item_id)? else {
            continue;
        };
        if !item.is_stock || !item.is_active {
            continue;
        }
        rows.push((item, s.bin_location, s.qty));
    }
    rows.sort_by(|a, b| {
        (a.1.is_none(), a.1.as_deref(), a.0.code.as_str()).cmp(&(
            b.1.is_none(),
            b.1.as_deref(),
            b.0.code.as_str(),
        ))
    });
    for (index, (item, _bin, qty)) in rows.iter().enumerate() {
        let system_qty = match mode {
            CountMode::Opening => 0,
            CountMode::Normal => *qty,
        };
        tx.stock_docs().insert_count_line(&NewCountLine {
            count_id,
            line_no: i64::try_from(index + 1).unwrap_or(i64::MAX),
            item_id: item.id,
            system_qty,
            note: None,
        })?;
    }
    Ok(())
}

fn to_count(row: &CountRow, lines: &[CountLineRow]) -> AppResult<StockCount> {
    let scope: CountScope = serde_json::from_str(&row.scope_json)
        .map_err(|e| AppError::internal(format!("stored count scope: {e}")))?;
    let counted = lines.iter().filter(|l| l.counted_qty.is_some()).count();
    Ok(StockCount {
        id: row.id,
        number: row.number.clone(),
        mode: parse_mode(&row.mode)?,
        status: parse_status(&row.status)?,
        business_date: row.business_date.clone(),
        scope,
        zero_uncounted: row.zero_uncounted,
        note: row.note.clone(),
        line_count: i64::try_from(lines.len()).unwrap_or(i64::MAX),
        counted_count: i64::try_from(counted).unwrap_or(i64::MAX),
        created_at: row.created_at.clone(),
        posted_at: row.posted_at.clone(),
        row_version: row.row_version,
    })
}

fn to_line(row: &CountLineRow, show_cost: bool) -> CountLine {
    CountLine {
        id: row.id,
        line_no: row.line_no,
        item_id: row.item_id,
        item_code: row.item_code.clone(),
        item_description: row.item_description.clone(),
        bin_location: row.bin_location.clone(),
        unit: row.unit.clone(),
        system_qty: row.system_qty,
        counted_qty: row.counted_qty,
        unit_cost: if show_cost { row.unit_cost } else { None },
        counted_by: row.counted_by,
        counted_at: row.counted_at.clone(),
        note: row.note.clone(),
        approved: row.approval_id.is_some(),
        last_cost: show_cost.then_some(row.last_cost),
    }
}

/// The count with its lines, ordered by line number.
fn detail(tx: &dyn Tx, count_id: i64, show_cost: bool) -> AppResult<StockCountDetail> {
    let row = tx.stock_docs().count(count_id)?.ok_or_else(not_found)?;
    let mut lines = tx.stock_docs().count_lines(count_id)?;
    lines.sort_by_key(|l| l.line_no);
    Ok(StockCountDetail {
        count: to_count(&row, &lines)?,
        lines: lines.iter().map(|l| to_line(l, show_cost)).collect(),
    })
}

/// Record the counted quantity of one item. A repeat opening count of an item
/// that already has an opening stock needs an Owner approval (F05-BR-004).
fn enter_count(
    app: &App,
    tx: &dyn Tx,
    count: &CountRow,
    actor: &Actor,
    at: &str,
    entry: &CountEntry<'_>,
) -> AppResult<()> {
    if entry.increment {
        stock::check_positive_qty(entry.counted_qty).map_err(inventory::stock_error)?;
    } else if entry.counted_qty < 0 {
        return Err(AppError::invalid(
            "counted_qty",
            "NEGATIVE",
            "A counted quantity cannot be negative",
        ));
    }
    if let Some(cost) = entry.unit_cost {
        stock::check_unit_cost(cost).map_err(inventory::stock_error)?;
    }
    let item = tx
        .items()
        .get(entry.item_id)?
        .ok_or_else(|| AppError::not_found("Item not found"))?;
    if !item.is_stock {
        return Err(AppError::invalid(
            "item_id",
            "NOT_STOCK",
            "Only stock items can be counted",
        ));
    }

    let lines = tx.stock_docs().count_lines(count.id)?;
    let existing = lines.iter().find(|l| l.item_id == item.id).cloned();
    let already_approved = existing.as_ref().and_then(|l| l.approval_id);
    let mut approval_id = already_approved;
    if count.mode == "OPENING"
        && already_approved.is_none()
        && tx.stock().has_movement_kind(item.id, "OPENING")?
        && !actor.allows(STOCK_OPENING_APPROVE)
    {
        let token = entry.approval_token.ok_or_else(|| {
            AppError::new(
                ErrorCode::ApprovalRequired,
                "This item already has an opening stock. An Owner approval is needed to count it again",
            )
        })?;
        let grant = app.approval_consume(
            tx,
            token,
            STOCK_OPENING_APPROVE,
            actor.user_id,
            Some(("item", item.id)),
        )?;
        approval_id = Some(grant.approval_id);
    }

    let mut line = match existing {
        Some(line) => line,
        None => {
            let next = lines.iter().map(|l| l.line_no).max().unwrap_or(0) + 1;
            let system_qty = if count.mode == "OPENING" {
                0
            } else {
                tx.stock().balance(item.id)?.qty
            };
            let id = tx.stock_docs().insert_count_line(&NewCountLine {
                count_id: count.id,
                line_no: next,
                item_id: item.id,
                system_qty,
                note: None,
            })?;
            tx.stock_docs()
                .count_line(id)?
                .ok_or_else(|| AppError::internal("new count line vanished"))?
        }
    };
    let counted = if entry.increment {
        line.counted_qty.unwrap_or(0) + entry.counted_qty
    } else {
        entry.counted_qty
    };
    line.counted_qty = Some(counted);
    line.unit_cost = entry.unit_cost.or(line.unit_cost);
    line.counted_by = Some(actor.user_id);
    line.counted_at = Some(at.to_string());
    if let Some(note) = entry.note {
        line.note = Some(note.trim().to_string()).filter(|n| !n.is_empty());
    }
    line.approval_id = approval_id;
    tx.stock_docs().save_count_line(&line)
}

/// Cents a FIFO issue of `qty` would cost now, unfunded part at `last_cost`.
fn fifo_loss_cents(tx: &dyn Tx, item_id: i64, qty: i64, last_cost: i64) -> AppResult<i64> {
    let mut layers = Vec::new();
    for row in tx.stock().open_layers(item_id)? {
        layers.push(Layer {
            id: row.id,
            date: DateYmd::parse(&row.business_date)
                .map_err(|e| AppError::internal(format!("stored layer date: {e}")))?,
            unit_cost: Money(row.unit_cost),
            qty_remaining: Qty(row.qty_remaining),
        });
    }
    let alloc = fifo::allocate(&mut layers, Qty(qty), Money(last_cost))
        .map_err(|e| AppError::internal(format!("loss cost: {e}")))?;
    Ok(stock::cents_of_e4(i128::from(alloc.cost_e4)))
}

/// Move a DRAFT count to COUNTING and bump its version.
fn touch_count(tx: &dyn Tx, mut count: CountRow) -> AppResult<()> {
    if count.status == "DRAFT" {
        count.status = "COUNTING".to_string();
    }
    count.row_version += 1;
    tx.stock_docs().save_count(&count)
}

impl App {
    /// F05-FR-020/021: start a count. The scope is snapshotted into lines now:
    /// system quantities are fixed, and an opening count starts at zero.
    pub fn stock_count_create(
        &self,
        ctx: &Ctx,
        req: StockCountCreateRequest,
    ) -> AppResult<StockCountDetail> {
        let actor = self.authorize(ctx, Some(STOCK_COUNT))?;
        let date = crate::gl_entries::document_date(
            self,
            &actor,
            "business_date",
            req.business_date.as_deref(),
        )?;
        let note = req
            .note
            .as_deref()
            .map(str::trim)
            .filter(|n| !n.is_empty())
            .map(str::to_string);
        let scope_json = serde_json::to_string(&req.scope)?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "stock_count_create",
                actor.user_id,
                &at,
                || {
                    let id = tx.stock_docs().insert_count(&NewCount {
                        mode: mode_str(req.mode),
                        business_date: &date.format(),
                        scope_json: &scope_json,
                        note: note.as_deref(),
                        snapshot_at: &at,
                        created_at: &at,
                        created_by: actor.user_id,
                    })?;
                    snapshot_lines(tx, id, req.mode, &req.scope)?;
                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "stock_count.created", "stock_count");
                    rec.entity_id = Some(id);
                    tx.audit().insert(&rec)?;
                    detail(tx, id, show)
                },
            )
        })
    }

    /// F05-FR-022: enter counted quantities for items (absolute values).
    pub fn stock_count_add_lines(
        &self,
        ctx: &Ctx,
        req: StockCountAddLinesRequest,
    ) -> AppResult<StockCountDetail> {
        let actor = self.authorize(ctx, Some(STOCK_COUNT))?;
        if req.lines.is_empty() {
            return Err(AppError::invalid(
                "lines",
                "REQUIRED",
                "Enter at least one line",
            ));
        }
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let count = open_count(tx, req.count_id)?;
            for input in &req.lines {
                enter_count(
                    self,
                    tx,
                    &count,
                    &actor,
                    &at,
                    &CountEntry {
                        item_id: input.item_id,
                        counted_qty: input.counted_qty,
                        unit_cost: input.unit_cost,
                        note: input.note.as_deref(),
                        approval_token: input.approval_token.as_deref(),
                        increment: false,
                    },
                )?;
            }
            let count_id = count.id;
            touch_count(tx, count)?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "stock_count.lines_entered",
                "stock_count",
            );
            rec.entity_id = Some(count_id);
            tx.audit().insert(&rec)?;
            detail(tx, count_id, show)
        })
    }

    /// F05-FR-023: a barcode scan adds one unit (or `qty`) to the item's count.
    pub fn stock_count_scan(
        &self,
        ctx: &Ctx,
        req: StockCountScanRequest,
    ) -> AppResult<StockCountDetail> {
        let actor = self.authorize(ctx, Some(STOCK_COUNT))?;
        let qty = req.qty.unwrap_or(1000);
        let barcode = req.barcode.trim().to_string();
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let count = open_count(tx, req.count_id)?;
            let item_id = tx
                .items()
                .find_id_by_barcode(&barcode)?
                .ok_or_else(|| AppError::not_found("No item has this barcode"))?;
            let count_id = count.id;
            enter_count(
                self,
                tx,
                &count,
                &actor,
                &at,
                &CountEntry {
                    item_id,
                    counted_qty: qty,
                    unit_cost: None,
                    note: None,
                    approval_token: req.approval_token.as_deref(),
                    increment: true,
                },
            )?;
            touch_count(tx, count)?;
            detail(tx, count_id, show)
        })
    }

    /// Stock counts, newest first (F05; the label source picker, F14). Capped at 200.
    pub fn stock_count_list(
        &self,
        ctx: &Ctx,
        req: StockCountListRequest,
    ) -> AppResult<StockCountListResponse> {
        self.authorize_any(ctx, &[STOCK_COUNT, STOCK_VIEW])?;
        let limit = req.limit.unwrap_or(50);
        if !(1..=200).contains(&limit) {
            return Err(AppError::invalid(
                "limit",
                "OUT_OF_RANGE",
                "The list takes between 1 and 200 counts",
            ));
        }
        let status = req.status.map(|s| match s {
            CountStatus::Draft => "DRAFT",
            CountStatus::Counting => "COUNTING",
            CountStatus::Posted => "POSTED",
            CountStatus::Cancelled => "CANCELLED",
        });
        self.read(|tx| {
            let mut counts = Vec::new();
            for row in tx.stock_docs().counts(status, limit)? {
                let lines = tx.stock_docs().count_lines(row.id)?;
                counts.push(to_count(&row, &lines)?);
            }
            Ok(StockCountListResponse { counts })
        })
    }

    pub fn stock_count_get(
        &self,
        ctx: &Ctx,
        req: StockCountIdRequest,
    ) -> AppResult<StockCountDetail> {
        let actor = self.authorize_any(ctx, &[STOCK_COUNT, STOCK_VIEW])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| detail(tx, req.count_id, show))
    }

    /// F05-FR-024: the difference per counted line, at the current on-hand. Values
    /// use the line's cost, or the last cost when none was entered.
    pub fn stock_count_variance(
        &self,
        ctx: &Ctx,
        req: StockCountIdRequest,
    ) -> AppResult<StockCountVariance> {
        let actor = self.authorize_any(ctx, &[STOCK_COUNT, STOCK_VIEW])?;
        let show = actor.allows(ITEMS_VIEW_COST);
        self.read(|tx| {
            let count = tx.stock_docs().count(req.count_id)?.ok_or_else(not_found)?;
            let mut lines = tx.stock_docs().count_lines(count.id)?;
            lines.sort_by_key(|l| l.line_no);
            let mut rows = Vec::new();
            let mut uncounted = 0i64;
            let mut gain = 0i64;
            let mut loss = 0i64;
            for line in &lines {
                let Some(counted) = line.counted_qty else {
                    uncounted += 1;
                    continue;
                };
                let current = tx.stock().balance(line.item_id)?.qty;
                let diff = stock::count_delta(counted, current);
                // A gain is valued at the entered cost (or last cost); a loss at
                // the FIFO cost it will take when posted.
                let value = if diff > 0 {
                    let cost = line.unit_cost.unwrap_or(line.last_cost);
                    stock::qty_value_cents(diff, cost)
                } else if diff < 0 {
                    -fifo_loss_cents(tx, line.item_id, -diff, line.last_cost)?
                } else {
                    0
                };
                if value > 0 {
                    gain += value;
                } else {
                    loss -= value;
                }
                rows.push(VarianceRow {
                    item_id: line.item_id,
                    item_code: line.item_code.clone(),
                    item_description: line.item_description.clone(),
                    system_qty: current,
                    counted_qty: Some(counted),
                    difference: Some(diff),
                    value: show.then_some(value),
                });
            }
            Ok(StockCountVariance {
                count_id: count.id,
                rows,
                uncounted,
                gain_value: show.then_some(gain),
                loss_value: show.then_some(loss),
            })
        })
    }

    /// F05-FR-025: post the count. One transaction: the CNT number, one movement
    /// and journal per changed item, and the status change.
    pub fn stock_count_post(
        &self,
        ctx: &Ctx,
        req: StockCountPostRequest,
    ) -> AppResult<StockCountPostResponse> {
        // F05-FR-023: posting adjusts stock, so it needs stock.adjust.approve (Manager,
        // Owner). The per-item repeat of an opening count is approved on entry
        // (stock.opening.approve, F05-BR-004), so posting is the same for both modes.
        let actor = self.authorize(ctx, Some(STOCK_ADJUST_APPROVE))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "stock_count_post",
                actor.user_id,
                &at,
                || {
                    let mut count = open_count(tx, req.count_id)?;
                    // The count is dated when it is posted, not when it was started, so
                    // a count started in a closed period can still be posted (F05-FR-023).
                    let date =
                        document_date(self, &actor, "business_date", req.business_date.as_deref())?;
                    count.business_date = date.format();
                    let mut lines = tx.stock_docs().count_lines(count.id)?;
                    lines.sort_by_key(|l| l.line_no);
                    if lines.iter().all(|l| l.counted_qty.is_none()) {
                        return Err(AppError::invalid(
                            "count_id",
                            "NOTHING_COUNTED",
                            "Count at least one item before posting",
                        ));
                    }
                    let zero = req.uncounted == UncountedMode::Zero;
                    let opening = count.mode == "OPENING";
                    // Checked before any movement: a zero-value gain or loss posts no journal,
                    // so `post_journal` would not refuse a closed period (F16-FR-011).
                    let period = ledger::period_for_date(tx, date, &at, actor.user_id)?;
                    ledger::require_open(&period)?;
                    let number = allocate_number(tx, "CNT", date.to_time().year())?;

                    let mut gain = 0i64;
                    let mut loss = 0i64;
                    let mut movements = 0i64;
                    for line in &lines {
                        let target = match line.counted_qty {
                            Some(c) => c,
                            None if zero && !opening => 0,
                            None => continue,
                        };
                        let on_hand = tx.stock().balance(line.item_id)?.qty;
                        let delta = stock::count_delta(target, on_hand);
                        if delta == 0 {
                            continue;
                        }
                        let item = tx
                            .items()
                            .get(line.item_id)?
                            .ok_or_else(|| AppError::internal("counted item vanished"))?;
                        let source = Source {
                            source_type: "STOCK_COUNT",
                            source_id: Some(count.id),
                            source_line_id: Some(line.id),
                        };
                        let narration = format!("Stock count {number}: {}", item.code);
                        if delta > 0 {
                            let kind = if opening {
                                MovementKind::Opening
                            } else {
                                MovementKind::CountGain
                            };
                            let cost = line.unit_cost.unwrap_or(item.last_cost);
                            if cost <= 0 {
                                return Err(AppError::invalid(
                                    "unit_cost",
                                    "REQUIRED",
                                    format!("Enter a unit cost for {} to count a gain", item.code),
                                ));
                            }
                            let Some(posted) = inventory::receive(
                                tx,
                                &Receipt {
                                    item_id: item.id,
                                    kind,
                                    qty: delta,
                                    unit_cost: cost,
                                    business_date: date,
                                    source,
                                    party_name: None,
                                    unit_price: None,
                                    user_id: actor.user_id,
                                    at: &at,
                                },
                            )?
                            else {
                                continue;
                            };
                            post_journal(
                                tx,
                                date,
                                narration,
                                source,
                                movement_lines(kind, posted.total_cost),
                                actor.user_id,
                                &at,
                            )?;
                            gain += posted.total_cost;
                        } else {
                            let kind = MovementKind::CountLoss;
                            let Some(posted) = inventory::issue(
                                tx,
                                &Issue {
                                    item_id: item.id,
                                    kind,
                                    qty: -delta,
                                    business_date: date,
                                    source,
                                    party_name: None,
                                    unit_price: None,
                                    user_id: actor.user_id,
                                    at: &at,
                                    gate: NegativeGate::default(),
                                },
                            )?
                            else {
                                continue;
                            };
                            post_journal(
                                tx,
                                date,
                                narration,
                                source,
                                movement_lines(kind, posted.total_cost),
                                actor.user_id,
                                &at,
                            )?;
                            loss -= posted.total_cost;
                        }
                        movements += 1;
                    }

                    count.status = "POSTED".to_string();
                    count.number = Some(number.clone());
                    count.zero_uncounted = zero;
                    count.posted_at = Some(at.clone());
                    count.posted_by = Some(actor.user_id);
                    count.row_version += 1;
                    tx.stock_docs().save_count(&count)?;

                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "stock_count.posted", "stock_count");
                    rec.entity_id = Some(count.id);
                    rec.entity_code = Some(number.clone());
                    tx.audit().insert(&rec)?;

                    let posted_count = tx.stock_docs().count(count.id)?.ok_or_else(not_found)?;
                    let lines = tx.stock_docs().count_lines(count.id)?;
                    Ok(StockCountPostResponse {
                        count: to_count(&posted_count, &lines)?,
                        movements,
                        gain_value: show.then_some(gain),
                        loss_value: show.then_some(loss),
                        warnings: Vec::new(),
                    })
                },
            )
        })
    }

    /// Cancel a count that has not been posted. Nothing is written to stock.
    pub fn stock_count_cancel(
        &self,
        ctx: &Ctx,
        req: StockCountIdRequest,
    ) -> AppResult<StockCountDetail> {
        let actor = self.authorize(ctx, Some(STOCK_COUNT))?;
        let at = self.now_iso();
        let show = actor.allows(ITEMS_VIEW_COST);
        self.write(|tx| {
            let mut count = open_count(tx, req.count_id)?;
            count.status = "CANCELLED".to_string();
            count.cancelled_at = Some(at.clone());
            count.cancelled_by = Some(actor.user_id);
            count.row_version += 1;
            let id = count.id;
            tx.stock_docs().save_count(&count)?;
            let mut rec =
                self.audit_record(ctx, actor.user_id, "stock_count.cancelled", "stock_count");
            rec.entity_id = Some(id);
            tx.audit().insert(&rec)?;
            detail(tx, id, show)
        })
    }
}
