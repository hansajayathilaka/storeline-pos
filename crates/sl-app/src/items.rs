//! F04 item catalogue: search, get, create, update, deactivate, card, barcode
//! generation and code suggestion. Price fields need `items.edit_price`; cost and
//! margin are removed without `items.view_cost`; a manual `last_cost` change
//! needs an Owner approval (F04-BR-003).

use crate::app::{App, Diff, idempotent};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{
    FitmentInput, FitmentRow, ItemPatch, ItemRow, ItemSearchQuery, NewItem, PriceHistoryRecord,
    PriceHistoryRow, RefId, Tx,
};
use crate::settings::module_enabled;
use serde_json::json;
use sl_contract::dto::{
    Item, ItemCard, ItemCodeType, ItemCreateRequest, ItemCreateResponse, ItemEquivalent,
    ItemFitment, ItemFitmentInput, ItemGenerateBarcodeResponse, ItemGetRequest, ItemIdRequest,
    ItemSearchHit, ItemSearchRequest, ItemSearchResponse, ItemSuggestCodeRequest,
    ItemSuggestCodeResponse, ItemUpdateRequest, ItemUpdateResponse, PriceHistoryEntry, RefKind,
    Warning,
};
use sl_contract::permissions::{
    ITEMS_EDIT, ITEMS_EDIT_PRICE, ITEMS_LAST_COST_APPROVE, ITEMS_VIEW_COST,
};
use sl_domain::barcode::{BarcodeKind, classify, internal_ean13, normalise_barcode};
use sl_domain::code::{BusinessCode, CodeKind};
use sl_domain::ids::ItemId;
use sl_domain::item_rules::{Vehicle, VehicleType, code_prefix, normalise_vehicles, suggest_code};
use sl_domain::settings::SettingKey;
use std::collections::BTreeMap;

/// F04-FR-015 / rule 8: warning key for a repeated part number + make.
pub const DUP_PART_NO: &str = "DUPLICATE_PART_NO";
/// F04-AC-005: a barcode already in use is a hard error, not a warning.
const MAX_DESCRIPTION: usize = 80;
const SEARCH_LIMIT: usize = 50;
const MANUAL: &str = "MANUAL";

fn dup_part_make(existing_id: i64) -> Warning {
    Warning {
        code: DUP_PART_NO.to_string(),
        key: DUP_PART_NO.to_string(),
        message: "Another item already uses this part number and make".to_string(),
        details: BTreeMap::from([("existing_item_id".to_string(), json!(existing_id))]),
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

fn to_fitment(row: &FitmentRow) -> ItemFitment {
    ItemFitment {
        vehicle_brand_id: row.vehicle_brand_id,
        vehicle_brand_name: row.vehicle_brand_name.clone(),
        vehicle_model_id: row.vehicle_model_id,
        vehicle_model_name: row.vehicle_model_name.clone(),
        is_universal: row.is_universal,
    }
}

/// An entry that an item newly takes: it must exist and be active (F04-BR-008).
/// `held` entries are already on the item and only have to exist.
fn check_entry(
    tx: &dyn Tx,
    kind: RefKind,
    id: i64,
    field: &str,
    what: &str,
    held: bool,
) -> AppResult<sl_contract::dto::RefEntry> {
    let entry = tx
        .refdata()
        .get(kind, &RefId::Id(id))?
        .ok_or_else(|| AppError::invalid(field, "NOT_FOUND", format!("{what} not found")))?;
    if !held && !entry.is_active {
        return Err(AppError::invalid(
            field,
            "INACTIVE",
            format!("{what} \"{}\" is deactivated", entry.name),
        ));
    }
    Ok(entry)
}

fn vehicle_of(row: &FitmentRow) -> Option<Vehicle> {
    if row.is_universal {
        return Some(Vehicle::Universal);
    }
    let brand_id = row.vehicle_brand_id?;
    Some(match row.vehicle_model_id {
        Some(model_id) => Vehicle::Model { brand_id, model_id },
        None => Vehicle::AllModels { brand_id },
    })
}

fn to_input(v: Vehicle) -> FitmentInput {
    let (vehicle_brand_id, vehicle_model_id) = match v {
        Vehicle::Universal => (None, None),
        Vehicle::AllModels { brand_id } => (Some(brand_id), None),
        Vehicle::Model { brand_id, model_id } => (Some(brand_id), Some(model_id)),
    };
    FitmentInput {
        vehicle_brand_id,
        vehicle_model_id,
        is_universal: v == Vehicle::Universal,
    }
}

/// Check and normalise the vehicles chosen for an item: brands and models exist,
/// a model goes with its own brand (F04-BR-007), no overlap (F04-BR-006) and a
/// vehicle not already in `current` is active (F04-BR-008).
fn check_fitments(
    tx: &dyn Tx,
    chosen: &[ItemFitmentInput],
    current: &[FitmentRow],
) -> AppResult<Vec<Vehicle>> {
    const FIELD: &str = "fitments";
    let mut vehicles = Vec::with_capacity(chosen.len());
    for f in chosen {
        vehicles.push(if f.is_universal {
            Vehicle::Universal
        } else if let Some(model_id) = f.vehicle_model_id {
            let model = check_entry(
                tx,
                RefKind::VehicleModel,
                model_id,
                FIELD,
                "Vehicle model",
                true,
            )?;
            let brand_id = model
                .brand_id
                .ok_or_else(|| AppError::internal("vehicle model without a brand"))?;
            if f.vehicle_brand_id.is_some_and(|b| b != brand_id) {
                return Err(AppError::invalid(
                    FIELD,
                    "BRAND_MISMATCH",
                    format!("Model \"{}\" belongs to another brand", model.name),
                ));
            }
            Vehicle::Model { brand_id, model_id }
        } else if let Some(brand_id) = f.vehicle_brand_id {
            check_entry(
                tx,
                RefKind::VehicleBrand,
                brand_id,
                FIELD,
                "Vehicle brand",
                true,
            )?;
            Vehicle::AllModels { brand_id }
        } else {
            return Err(AppError::invalid(
                FIELD,
                "REQUIRED",
                "Choose a vehicle brand, a model or Universal",
            ));
        });
    }
    let vehicles = normalise_vehicles(&vehicles);
    let held: Vec<Vehicle> = current.iter().filter_map(vehicle_of).collect();
    for v in vehicles.iter().filter(|v| !held.contains(v)) {
        match *v {
            Vehicle::Universal => {}
            Vehicle::AllModels { brand_id } => {
                check_entry(
                    tx,
                    RefKind::VehicleBrand,
                    brand_id,
                    FIELD,
                    "Vehicle brand",
                    false,
                )?;
            }
            Vehicle::Model { brand_id, model_id } => {
                check_entry(
                    tx,
                    RefKind::VehicleBrand,
                    brand_id,
                    FIELD,
                    "Vehicle brand",
                    false,
                )?;
                check_entry(
                    tx,
                    RefKind::VehicleModel,
                    model_id,
                    FIELD,
                    "Vehicle model",
                    false,
                )?;
            }
        }
    }
    Ok(vehicles)
}

/// The vehicles of an item as display text (F04-FR-018), for the audit trail.
fn vehicles_text(rows: &[FitmentRow]) -> String {
    rows.iter()
        .map(|f| {
            if f.is_universal {
                return "Universal".to_string();
            }
            let brand = f.vehicle_brand_name.as_deref().unwrap_or_default();
            match f.vehicle_model_name.as_deref() {
                Some(model) => format!("{brand} {model}"),
                None => format!("{brand} (all models)"),
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn to_item(row: &ItemRow, show_cost: bool) -> Item {
    Item {
        id: row.id,
        code: row.code.clone(),
        part_no: row.part_no.clone(),
        description: row.description.clone(),
        make_id: row.make_id,
        make_name: row.make_name.clone(),
        category_id: row.category_id,
        category_name: row.category_name.clone(),
        country_id: row.country_id,
        tax_code_id: row.tax_code_id,
        unit: row.unit.clone(),
        is_stock: row.is_stock,
        bin_location: row.bin_location.clone(),
        selling_price: row.selling_price,
        min_price: row.min_price,
        last_cost: show_cost.then_some(row.last_cost),
        last_supplier_discount_bp: show_cost.then_some(row.last_supplier_discount_bp),
        margin_bp: show_cost.then_some(row.margin_bp),
        preferred_supplier_id: row.preferred_supplier_id,
        reorder_level: row.reorder_level,
        reorder_qty: row.reorder_qty,
        notes: row.notes.clone(),
        is_sundry: row.is_sundry,
        is_active: row.is_active,
        row_version: row.row_version,
        barcodes: row.barcodes.clone(),
        fitments: row.fitments.iter().map(to_fitment).collect(),
    }
}

fn parse_item_code(code: &str) -> AppResult<String> {
    BusinessCode::parse(CodeKind::Item, code)
        .map(|c| c.as_str().to_string())
        .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Item code: {e}")))
}

fn parse_unit(unit: &str) -> AppResult<String> {
    let u = unit.trim().to_uppercase();
    if u.is_empty() || u.chars().count() > 10 {
        Err(AppError::invalid(
            "unit",
            "INVALID_UNIT",
            "A unit code is required",
        ))
    } else {
        Ok(u)
    }
}

fn parse_description(description: &str) -> AppResult<String> {
    let d = require_text("description", description, "Description")?;
    if d.chars().count() > MAX_DESCRIPTION {
        return Err(AppError::invalid(
            "description",
            "TOO_LONG",
            format!("Description is up to {MAX_DESCRIPTION} characters"),
        ));
    }
    Ok(d)
}

fn parse_barcode(raw: &str) -> AppResult<(String, &'static str)> {
    let b = normalise_barcode(raw);
    if b.is_empty() {
        return Err(AppError::invalid(
            "barcode",
            "INVALID_BARCODE",
            "Barcode is required",
        ));
    }
    let kind = match classify(&b) {
        BarcodeKind::Ean13 if b.starts_with('2') => "INTERNAL",
        BarcodeKind::Ean13 => "EAN13",
        BarcodeKind::Upc => "UPC",
        BarcodeKind::Code128 => "CODE128",
    };
    Ok((b, kind))
}

impl App {
    /// F04-FR-010: search by code prefix, exact barcode, part number and words
    /// in description/make/category/vehicle/bin. Cost columns are stripped
    /// without `items.view_cost`.
    pub fn items_search(&self, ctx: &Ctx, req: ItemSearchRequest) -> AppResult<ItemSearchResponse> {
        let actor = self.authorize(ctx, None)?;
        let show_cost = actor.allows(ITEMS_VIEW_COST);
        let query = ItemSearchQuery {
            query: req.query.clone(),
            category_id: req.category_id,
            make_id: req.make_id,
            vehicle_model_id: req.vehicle_model_id,
            vehicle_brand_id: req.vehicle_brand_id,
            in_stock_only: req.in_stock_only.unwrap_or(false),
            include_inactive: req.include_inactive.unwrap_or(false),
            limit: req.limit.map_or(SEARCH_LIMIT, |l| l.clamp(1, 200) as usize),
        };
        let hits = self.read(|tx| {
            let rows = tx.items().search(&query)?;
            rows.into_iter()
                .map(|r| {
                    let equivalents = tx
                        .items()
                        .equivalents(r.id)?
                        .into_iter()
                        .filter_map(|id| tx.items().get(id).transpose())
                        .collect::<AppResult<Vec<_>>>()?;
                    Ok(ItemSearchHit {
                        id: r.id,
                        code: r.code,
                        part_no: r.part_no,
                        description: r.description,
                        make: r.make,
                        category: r.category,
                        vehicles: r.vehicles,
                        bin_location: r.bin_location,
                        on_hand: r.on_hand,
                        selling_price: r.selling_price,
                        last_cost: show_cost.then_some(r.last_cost),
                        equivalents: equivalents
                            .into_iter()
                            .map(|e| ItemEquivalent {
                                id: e.id,
                                code: e.code,
                                description: e.description,
                                on_hand: 0,
                            })
                            .collect(),
                    })
                })
                .collect::<AppResult<Vec<_>>>()
        })?;
        Ok(ItemSearchResponse { hits })
    }

    /// F04-FR-001: get one item by id, code or barcode.
    pub fn items_get(&self, ctx: &Ctx, req: ItemGetRequest) -> AppResult<Item> {
        let actor = self.authorize(ctx, None)?;
        let show_cost = actor.allows(ITEMS_VIEW_COST);
        let id = match (req.id, req.code.as_deref(), req.barcode.as_deref()) {
            (Some(id), None, None) => id,
            (None, Some(code), None) => {
                let code = parse_item_code(code)?;
                self.read(|tx| {
                    let item = tx.items().find_by_code(&code)?;
                    item.map(|i| i.id)
                        .ok_or_else(|| AppError::not_found("Item not found"))
                })?
            }
            (None, None, Some(barcode)) => {
                let barcode = normalise_barcode(barcode);
                self.read(|tx| {
                    tx.items()
                        .find_id_by_barcode(&barcode)?
                        .ok_or_else(|| AppError::not_found("Item not found"))
                })?
            }
            (None, None, None) => {
                return Err(AppError::invalid(
                    "id",
                    "REQUIRED",
                    "Give an item id, code or barcode",
                ));
            }
            _ => {
                return Err(AppError::invalid(
                    "id",
                    "AMBIGUOUS",
                    "Give exactly one of id, code or barcode",
                ));
            }
        };
        let row = self
            .read(|tx| tx.items().get(id))?
            .ok_or_else(|| AppError::not_found("Item not found"))?;
        Ok(to_item(&row, show_cost))
    }

    /// F04-FR-001 / §6.1: create an item (or quick-add from a GRN). `code` empty
    /// → server suggestion; `selling_price` absent/0 for callers without
    /// `items.edit_price`.
    pub fn items_create(&self, ctx: &Ctx, req: ItemCreateRequest) -> AppResult<ItemCreateResponse> {
        let actor = self.authorize(ctx, Some(ITEMS_EDIT))?;
        let tax_code = req.tax_code_id;
        self.read(|tx| crate::tax::check_item_code(tx, tax_code))?;
        let can_price = actor.allows(ITEMS_EDIT_PRICE);
        let description = parse_description(&req.description)?;
        let category_id = Some(req.category_id);
        let unit = parse_unit(&req.unit)?;
        let selling_price = req.selling_price.unwrap_or(0);
        let min_price = req.min_price;
        let margin_bp = req.margin_bp.unwrap_or(0);
        if !can_price && (selling_price != 0 || min_price.is_some() || req.margin_bp.is_some()) {
            return Err(AppError::forbidden(
                "You do not have the permission `items.edit_price`",
            ));
        }
        if selling_price < 0 {
            return Err(AppError::invalid(
                "selling_price",
                "NEGATIVE",
                "Selling price cannot be negative",
            ));
        }
        if let Some(min) = min_price
            && min > selling_price
        {
            return Err(AppError::invalid(
                "min_price",
                "ABOVE_SELLING",
                "Minimum price cannot be above the selling price",
            ));
        }

        let barcode = req.barcode.as_deref().map(parse_barcode).transpose()?;
        let part_no = req
            .part_no
            .as_deref()
            .map(|p| p.trim().to_string())
            .filter(|p| !p.is_empty());
        let at = self.now_iso();

        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "items_create",
                actor.user_id,
                &at,
                || {
                    // Resolve the code: explicit, or a server suggestion.
                    let code = match req.code.as_deref().map(str::trim).filter(|c| !c.is_empty()) {
                        Some(c) => parse_item_code(c)?,
                        None => self.suggest_code_in(tx, req.category_id, None, ItemCodeType::G)?,
                    };
                    if tx.items().find_by_code(&code)?.is_some() {
                        return Err(AppError::conflict(format!(
                            "Item code {code} is already used"
                        )));
                    }
                    if let Some((b, _)) = &barcode
                        && let Some(owner) = tx.items().barcode_owner(b)?
                    {
                        return Err(AppError::conflict(
                            "This barcode already belongs to another item",
                        )
                        .with_details(json!({ "item_id": owner })));
                    }

                    check_entry(
                        tx,
                        RefKind::Category,
                        req.category_id,
                        "category_id",
                        "Category",
                        false,
                    )?;
                    if let Some(make) = req.make_id {
                        check_entry(tx, RefKind::Make, make, "make_id", "Make", false)?;
                    }
                    let vehicles = check_fitments(tx, &req.fitments, &[])?;

                    let mut warnings = Vec::new();
                    if let Some(pn) = &part_no {
                        let dup = tx.items().duplicate_part_make(pn, req.make_id, None)?;
                        if let Some(other) = dup {
                            warnings.push(dup_part_make(other));
                        }
                    }
                    require_acknowledged(&warnings, &req.acknowledged_warnings)?;

                    let margin = if can_price { margin_bp } else { 0 };
                    let id = tx.items().insert(
                        &NewItem {
                            code: code.clone(),
                            part_no: part_no.clone(),
                            description: description.clone(),
                            make_id: req.make_id,
                            category_id,
                            country_id: req.country_id,
                            tax_code_id: req.tax_code_id,
                            unit: unit.clone(),
                            is_stock: req.is_stock,
                            bin_location: req.bin_location.clone(),
                            selling_price,
                            min_price,
                            last_cost: 0,
                            margin_bp: margin,
                            preferred_supplier_id: req.preferred_supplier_id,
                            reorder_level: req.reorder_level.unwrap_or(0),
                            reorder_qty: req.reorder_qty.unwrap_or(0),
                            notes: req.notes.clone(),
                        },
                        &at,
                        actor.user_id,
                    )?;
                    if let Some((b, kind)) = &barcode {
                        tx.items().add_barcode(id, b, kind)?;
                    }
                    let fitments: Vec<FitmentInput> =
                        vehicles.iter().copied().map(to_input).collect();
                    tx.items().set_fitments(id, &fitments)?;

                    let mut diff = Diff::default();
                    diff.set("code", &code);
                    diff.set("description", &description);
                    let mut rec = self.audit_record(ctx, actor.user_id, "item.created", "item");
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(code.clone());
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;

                    let row = tx
                        .items()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("new item vanished"))?;
                    Ok(ItemCreateResponse {
                        item: to_item(&row, actor.allows(ITEMS_VIEW_COST)),
                        warnings,
                    })
                },
            )
        })
    }

    /// F04-FR-001/007: edit master fields and prices. Price changes write the
    /// price history and need `items.edit_price`; a manual `last_cost` change
    /// needs an Owner approval (F04-BR-003).
    pub fn items_update(&self, ctx: &Ctx, req: ItemUpdateRequest) -> AppResult<ItemUpdateResponse> {
        let actor = self.authorize(ctx, Some(ITEMS_EDIT))?;
        let tax_code = req.tax_code_id;
        self.read(|tx| crate::tax::check_item_code(tx, tax_code))?;
        let can_price = actor.allows(ITEMS_EDIT_PRICE);
        // Only a holder of the Owner-only approval permission may change the
        // last cost without a token (F04-BR-003).
        let can_approve_cost = actor.allows(ITEMS_LAST_COST_APPROVE);
        if req.clear_make && req.make_id.is_some() {
            return Err(AppError::invalid(
                "clear_make",
                "AMBIGUOUS",
                "Either choose a make or clear it, not both",
            ));
        }
        let mut patch = ItemPatch {
            code: req.code.clone(),
            part_no: req.part_no.clone(),
            description: req.description.clone(),
            make_id: req.make_id,
            clear_make: req.clear_make,
            touch: false,
            category_id: req.category_id,
            country_id: req.country_id,
            tax_code_id: req.tax_code_id,
            unit: req.unit.clone(),
            is_stock: req.is_stock,
            bin_location: req.bin_location.clone(),
            selling_price: req.selling_price,
            min_price: req.min_price,
            last_cost: req.last_cost,
            margin_bp: req.margin_bp,
            preferred_supplier_id: req.preferred_supplier_id,
            reorder_level: req.reorder_level,
            reorder_qty: req.reorder_qty,
            notes: req.notes.clone(),
        };
        let price_change = patch.selling_price.is_some()
            || patch.min_price.is_some()
            || patch.margin_bp.is_some()
            || patch.last_cost.is_some();
        if price_change && !can_price {
            return Err(AppError::forbidden(
                "You do not have the permission `items.edit_price`",
            ));
        }
        if let Some(c) = &patch.code {
            parse_item_code(c)?;
        }
        if let Some(d) = &patch.description {
            parse_description(d)?;
        }
        if let Some(u) = &patch.unit {
            parse_unit(u)?;
        }
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .items()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Item not found"))?;
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("item"));
            }
            if let Some(make) = patch.make_id {
                let held = before.make_id == Some(make);
                check_entry(tx, RefKind::Make, make, "make_id", "Make", held)?;
            }
            if let Some(category) = patch.category_id {
                let held = before.category_id == Some(category);
                check_entry(
                    tx,
                    RefKind::Category,
                    category,
                    "category_id",
                    "Category",
                    held,
                )?;
            }
            // The new vehicles, only when they differ from the saved ones.
            let vehicles = match &req.fitments {
                Some(chosen) => {
                    let new = check_fitments(tx, chosen, &before.fitments)?;
                    let old: Vec<Vehicle> = before.fitments.iter().filter_map(vehicle_of).collect();
                    (new != old).then_some(new)
                }
                None => None,
            };
            // Duplicate part no. + make warns (F04-FR-015).
            let part_no = patch.part_no.clone().or_else(|| before.part_no.clone());
            let make_id = if patch.clear_make {
                None
            } else {
                patch.make_id.or(before.make_id)
            };
            let mut warnings = Vec::new();
            if let Some(pn) = part_no.as_deref().filter(|p| !p.is_empty())
                && let Some(other) = tx.items().duplicate_part_make(pn, make_id, Some(req.id))?
            {
                warnings.push(dup_part_make(other));
            }
            require_acknowledged(&warnings, &req.acknowledged_warnings)?;

            // Manual last-cost change needs an Owner approval token, issued for
            // this item to this user, unless the actor is an approver themself
            // (F04-BR-003).
            let last_cost_changed = patch.last_cost.is_some_and(|v| v != before.last_cost);
            if last_cost_changed && !can_approve_cost {
                let token = req.approval_token.as_deref().ok_or_else(|| {
                    AppError::new(
                        sl_contract::ErrorCode::ApprovalRequired,
                        "A manual last-cost change needs an Owner approval",
                    )
                })?;
                self.approval_consume(
                    tx,
                    token,
                    ITEMS_LAST_COST_APPROVE,
                    actor.user_id,
                    Some(("item", req.id)),
                )?;
            }
            if let Some(sp) = patch.selling_price
                && sp < 0
            {
                return Err(AppError::invalid(
                    "selling_price",
                    "NEGATIVE",
                    "Selling price cannot be negative",
                ));
            }
            let selling = patch.selling_price.unwrap_or(before.selling_price);
            let min = patch.min_price.or(before.min_price);
            if let Some(m) = min
                && m > selling
            {
                return Err(AppError::invalid(
                    "min_price",
                    "ABOVE_SELLING",
                    "Minimum price cannot be above the selling price",
                ));
            }

            if let Some(vehicles) = &vehicles {
                let fitments: Vec<FitmentInput> = vehicles.iter().copied().map(to_input).collect();
                tx.items().set_fitments(req.id, &fitments)?;
                patch.touch = true;
            }
            tx.items().update(req.id, &patch, &at, actor.user_id)?;
            let after = tx
                .items()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("item vanished"))?;

            // Price history + audit diff for changed price fields.
            let mut diff = Diff::default();
            for (col, field, old, new) in [
                (
                    "selling_price",
                    "SELLING_PRICE",
                    before.selling_price,
                    after.selling_price,
                ),
                ("last_cost", "LAST_COST", before.last_cost, after.last_cost),
                ("margin_bp", "MARGIN", before.margin_bp, after.margin_bp),
            ] {
                if old != new {
                    tx.items().add_price_history(
                        req.id,
                        &PriceHistoryRecord {
                            field: field.to_string(),
                            old_value: Some(old),
                            new_value: Some(new),
                            source: MANUAL.to_string(),
                            source_id: None,
                            at: at.clone(),
                            by: actor.user_id,
                        },
                    )?;
                    diff.field(col, &old, &new);
                }
            }
            if before.min_price != after.min_price {
                tx.items().add_price_history(
                    req.id,
                    &PriceHistoryRecord {
                        field: "MIN_PRICE".to_string(),
                        old_value: before.min_price,
                        new_value: after.min_price,
                        source: MANUAL.to_string(),
                        source_id: None,
                        at: at.clone(),
                        by: actor.user_id,
                    },
                )?;
                diff.field("min_price", &before.min_price, &after.min_price);
            }
            diff.field("code", &before.code, &after.code);
            diff.field("description", &before.description, &after.description);
            diff.field("unit", &before.unit, &after.unit);
            diff.field("is_stock", &before.is_stock, &after.is_stock);
            diff.field("make", &before.make_name, &after.make_name);
            diff.field("category", &before.category_name, &after.category_name);
            diff.field(
                "vehicles",
                &vehicles_text(&before.fitments),
                &vehicles_text(&after.fitments),
            );
            if !diff.is_empty() {
                let mut rec = self.audit_record(ctx, actor.user_id, "item.updated", "item");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(after.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(ItemUpdateResponse {
                item: to_item(&after, actor.allows(ITEMS_VIEW_COST)),
                warnings,
            })
        })
    }

    /// F04-FR-014: a deactivated item is hidden from search by default.
    pub fn items_deactivate(&self, ctx: &Ctx, req: ItemIdRequest) -> AppResult<Item> {
        let actor = self.authorize(ctx, Some(ITEMS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .items()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Item not found"))?;
            if before.is_active {
                tx.items().set_active(req.id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec = self.audit_record(ctx, actor.user_id, "item.deactivated", "item");
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.code.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            let row = tx
                .items()
                .get(req.id)?
                .ok_or_else(|| AppError::internal("item vanished"))?;
            Ok(to_item(&row, actor.allows(ITEMS_VIEW_COST)))
        })
    }

    /// F04-FR-009: item card. FIFO value and cost/margin price history are
    /// hidden without `items.view_cost`.
    pub fn items_card(&self, ctx: &Ctx, req: ItemIdRequest) -> AppResult<ItemCard> {
        let actor = self.authorize(ctx, None)?;
        let show_cost = actor.allows(ITEMS_VIEW_COST);
        let (row, on_hand, fifo_value, history) = self.read(|tx| {
            let row = tx
                .items()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Item not found"))?;
            let on_hand = tx
                .stock()
                .on_hand(&[req.id])?
                .into_iter()
                .map(|b| b.qty)
                .next()
                .unwrap_or(0);
            let fifo_value = tx
                .stock()
                .on_hand(&[req.id])?
                .into_iter()
                .map(|b| b.value)
                .next()
                .unwrap_or(0);
            let history = tx.items().price_history(req.id)?;
            Ok((row, on_hand, fifo_value, history))
        })?;
        let price_history = history
            .iter()
            .filter(|h| show_cost || matches!(h.field.as_str(), "SELLING_PRICE" | "MIN_PRICE"))
            .map(to_history_entry)
            .collect();
        Ok(ItemCard {
            item: to_item(&row, show_cost),
            on_hand,
            fifo_value: show_cost.then_some(fifo_value),
            price_history,
        })
    }

    /// F04-FR-004: generate an internal EAN-13 barcode for the item.
    pub fn items_generate_barcode(
        &self,
        ctx: &Ctx,
        req: ItemIdRequest,
    ) -> AppResult<ItemGenerateBarcodeResponse> {
        let actor = self.authorize(ctx, Some(ITEMS_EDIT))?;
        let exists = self.read(|tx| tx.items().get(req.id).map(|i| i.is_some()))?;
        if !exists {
            return Err(AppError::not_found("Item not found"));
        }
        let barcode = internal_ean13(ItemId::new(req.id)).map_err(|_| {
            AppError::invalid("id", "OUT_OF_RANGE", "Item id is out of barcode range")
        })?;
        self.write(|tx| {
            if let Some(owner) = tx.items().barcode_owner(&barcode)?
                && owner != req.id
            {
                return Err(AppError::conflict(
                    "This barcode already belongs to another item",
                ));
            }
            if tx.items().find_id_by_barcode(&barcode)?.is_none() {
                tx.items().add_barcode(req.id, &barcode, "INTERNAL")?;
            }
            let mut rec = self.audit_record(ctx, actor.user_id, "item.barcode_generated", "item");
            rec.entity_id = Some(req.id);
            rec.summary = Some(barcode.clone());
            tx.audit().insert(&rec)?;
            Ok(())
        })?;
        Ok(ItemGenerateBarcodeResponse { barcode })
    }

    /// F04-FR-002: suggest the next item code from category, model and type.
    pub fn items_suggest_code(
        &self,
        ctx: &Ctx,
        req: ItemSuggestCodeRequest,
    ) -> AppResult<ItemSuggestCodeResponse> {
        self.authorize(ctx, Some(ITEMS_EDIT))?;
        self.read(|tx| {
            let code =
                self.suggest_code_in(tx, req.category_id, req.vehicle_model_id, req.vehicle_type)?;
            Ok(ItemSuggestCodeResponse { code })
        })
    }

    /// Build the suggested code inside a transaction: type letter + category
    /// short code + model short code + next sequence (F04-FR-002). The type letter
    /// is left out while the vehicles module is off (F04-BR-011).
    fn suggest_code_in(
        &self,
        tx: &dyn Tx,
        category_id: i64,
        vehicle_model_id: Option<i64>,
        code_type: ItemCodeType,
    ) -> AppResult<String> {
        let category = tx
            .refdata()
            .get(RefKind::Category, &crate::ports::RefId::Id(category_id))?
            .ok_or_else(|| AppError::invalid("category_id", "NOT_FOUND", "Category not found"))?;
        let cat_short = category.short_code.unwrap_or_default();
        let model_short = match vehicle_model_id {
            Some(m) => tx
                .refdata()
                .get(RefKind::VehicleModel, &crate::ports::RefId::Id(m))?
                .map(|e| e.short_code.unwrap_or_default())
                .unwrap_or_default(),
            None => String::new(),
        };
        let vehicle_type =
            module_enabled(tx, SettingKey::ModulesVehicles)?.then_some(match code_type {
                ItemCodeType::M => VehicleType::Motorcycle,
                ItemCodeType::T => VehicleType::ThreeWheeler,
                ItemCodeType::G => VehicleType::General,
            });
        let prefix = code_prefix(vehicle_type, &cat_short, &model_short);
        let sequence = tx.items().next_code_sequence(&prefix)?;
        Ok(suggest_code(
            vehicle_type,
            &cat_short,
            &model_short,
            sequence,
        ))
    }
}

fn to_history_entry(h: &PriceHistoryRow) -> PriceHistoryEntry {
    PriceHistoryEntry {
        id: h.id,
        field: h.field.clone(),
        old_value: h.old_value,
        new_value: h.new_value,
        changed_at: h.changed_at.clone(),
        changed_by: h.changed_by.clone(),
        source: h.source.clone(),
    }
}
