//! F03 reference lists: categories, makes, vehicle brands and models,
//! countries, units and banks. Items reference entries by id, so a rename
//! shows everywhere (F03-FR-002); an entry in use is deactivated, never
//! deleted (F03-FR-003); duplicates are merged (F03-FR-004).

use crate::app::{App, Diff, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{RefId, RefValues, Tx};
use serde_json::json;
use sl_contract::dto::{
    Empty, RefEntry, RefFields, RefKey, RefKind, RefUsage, RefdataCreateRequest, RefdataKeyRequest,
    RefdataListRequest, RefdataListResponse, RefdataMergeRequest, RefdataMergeResponse,
    RefdataUpdateRequest,
};
use sl_contract::permissions::REFDATA_EDIT;
use sl_domain::code::name_key;

const MAX_NAME: usize = 60;

fn entity_type(kind: RefKind) -> String {
    kind.as_str().to_ascii_lowercase()
}

pub(crate) fn ref_id(kind: RefKind, key: &RefKey) -> AppResult<RefId> {
    if kind.keyed_by_code() {
        key.code
            .as_deref()
            .map(|c| RefId::Code(c.trim().to_uppercase()))
            .ok_or_else(|| AppError::invalid("key.code", "REQUIRED", "A unit is chosen by code"))
    } else {
        key.id
            .map(RefId::Id)
            .ok_or_else(|| AppError::invalid("key.id", "REQUIRED", "An entry id is required"))
    }
}

fn not_allowed(field: &str, kind: RefKind) -> AppError {
    AppError::invalid(
        field,
        "NOT_ALLOWED",
        format!("`{field}` does not apply to {}", entity_type(kind)),
    )
}

fn parse_code(field: &str, raw: &str, max: usize) -> AppResult<String> {
    let code = raw.trim().to_uppercase();
    if code.is_empty()
        || code.chars().count() > max
        || !code.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
    {
        return Err(AppError::invalid(
            field,
            "INVALID_CODE",
            format!("Use 1 to {max} letters, digits or `-`"),
        ));
    }
    Ok(code)
}

/// Check that each field belongs to the list, trim and case the values
/// (F03-BR-001: category, make and vehicle model names are upper-case).
fn normalise(kind: RefKind, f: &RefFields) -> AppResult<RefValues> {
    use RefKind as K;
    let trimmed = f.name.split_whitespace().collect::<Vec<_>>().join(" ");
    let name = match kind {
        K::Category | K::Make | K::VehicleModel => trimmed.to_uppercase(),
        _ => trimmed,
    };
    if name.is_empty() || name.chars().count() > MAX_NAME {
        return Err(AppError::invalid(
            "name",
            "REQUIRED",
            format!("Name is required (up to {MAX_NAME} characters)"),
        ));
    }
    let key = name_key(&name);
    if key.is_empty() {
        return Err(AppError::invalid(
            "name",
            "INVALID_NAME",
            "Name needs at least one letter or digit",
        ));
    }

    let has_code = matches!(kind, K::Unit | K::Bank);
    let code = match (&f.code, has_code) {
        (Some(c), true) => Some(parse_code(
            "code",
            c,
            if kind == K::Unit { 10 } else { 20 },
        )?),
        (None, true) => {
            return Err(AppError::invalid("code", "REQUIRED", "A code is required"));
        }
        (Some(_), false) => return Err(not_allowed("code", kind)),
        (None, false) => None,
    };
    if kind != K::Category {
        if f.parent_id.is_some() {
            return Err(not_allowed("parent_id", kind));
        }
        if f.default_margin_bp.is_some() {
            return Err(not_allowed("default_margin_bp", kind));
        }
    }
    if let Some(m) = f.default_margin_bp
        && !(0..=100_000).contains(&m)
    {
        return Err(AppError::invalid(
            "default_margin_bp",
            "OUT_OF_RANGE",
            "Margin must be 0 % to 1000 %",
        ));
    }
    let short_code = match &f.short_code {
        Some(_) if !matches!(kind, K::Category | K::VehicleModel) => {
            return Err(not_allowed("short_code", kind));
        }
        Some(s) if s.trim().is_empty() => None,
        Some(s) => Some(parse_code("short_code", s, 10)?),
        None => None,
    };
    if kind != K::VehicleModel {
        if f.brand_id.is_some() {
            return Err(not_allowed("brand_id", kind));
        }
        if f.vehicle_type.is_some() {
            return Err(not_allowed("vehicle_type", kind));
        }
    } else {
        if f.brand_id.is_none() {
            return Err(AppError::invalid(
                "brand_id",
                "REQUIRED",
                "Choose the vehicle brand",
            ));
        }
        if f.vehicle_type.is_none() {
            return Err(AppError::invalid(
                "vehicle_type",
                "REQUIRED",
                "Choose motorcycle or three-wheeler",
            ));
        }
    }
    if kind != K::Unit && f.allows_decimal.is_some() {
        return Err(not_allowed("allows_decimal", kind));
    }

    Ok(RefValues {
        name,
        name_key: key,
        code,
        parent_id: f.parent_id,
        default_margin_bp: f.default_margin_bp,
        short_code,
        brand_id: f.brand_id,
        vehicle_type: f.vehicle_type.map(|v| v.as_str().to_string()),
        allows_decimal: if kind == K::Unit {
            Some(f.allows_decimal.unwrap_or(false))
        } else {
            None
        },
    })
}

fn same_entry(kind: RefKind, entry: &RefEntry, id: Option<&RefId>) -> bool {
    match id {
        Some(RefId::Id(i)) => entry.id == Some(*i),
        Some(RefId::Code(c)) => kind.keyed_by_code() && entry.code.as_deref() == Some(c.as_str()),
        None => false,
    }
}

/// F03-FR-005 / F03-BR-001/002: a name that matches another entry of the same
/// list (ignoring case, spaces and punctuation; within the brand for models),
/// or a repeated code, is refused and the existing entry is returned in
/// `details.existing`.
fn check_duplicates(
    tx: &dyn Tx,
    kind: RefKind,
    v: &RefValues,
    this: Option<&RefId>,
) -> AppResult<()> {
    for e in tx.refdata().list(kind, true)? {
        if same_entry(kind, &e, this) {
            continue;
        }
        let same_scope = kind != RefKind::VehicleModel || e.brand_id == v.brand_id;
        let name_dup = same_scope && name_key(&e.name) == v.name_key;
        let code_dup = v.code.is_some() && e.code == v.code;
        // Only category short codes are unique (F03-BR-005).
        let short_dup =
            kind == RefKind::Category && v.short_code.is_some() && e.short_code == v.short_code;
        if name_dup || code_dup || short_dup {
            let (what, message) = if code_dup {
                (
                    "code",
                    format!("\"{}\" already exists in this list", e.name),
                )
            } else if name_dup {
                (
                    "name",
                    format!("\"{}\" already exists in this list", e.name),
                )
            } else {
                (
                    "short_code",
                    format!("This short code is already used by \"{}\"", e.name),
                )
            };
            return Err(AppError::conflict(message)
                .with_details(json!({ "reason": "DUPLICATE", "field": what, "existing": e })));
        }
    }
    Ok(())
}

/// Categories have at most two levels (F03 §3); vehicle models need a brand.
fn check_links(tx: &dyn Tx, kind: RefKind, v: &RefValues, this: Option<&RefId>) -> AppResult<()> {
    if let Some(parent) = v.parent_id {
        if this == Some(&RefId::Id(parent)) {
            return Err(AppError::invalid(
                "parent_id",
                "INVALID_PARENT",
                "A category cannot be its own parent",
            ));
        }
        let p = tx
            .refdata()
            .get(RefKind::Category, &RefId::Id(parent))?
            .ok_or_else(|| AppError::invalid("parent_id", "NOT_FOUND", "Parent not found"))?;
        if p.parent_id.is_some() {
            return Err(AppError::invalid(
                "parent_id",
                "TOO_DEEP",
                "Categories have at most two levels",
            ));
        }
        if let Some(RefId::Id(id)) = this {
            let has_children = tx
                .refdata()
                .list(RefKind::Category, true)?
                .iter()
                .any(|c| c.parent_id == Some(*id));
            if has_children {
                return Err(AppError::invalid(
                    "parent_id",
                    "TOO_DEEP",
                    "A category with sub-categories cannot have a parent",
                ));
            }
        }
    }
    if kind == RefKind::VehicleModel
        && let Some(b) = v.brand_id
        && tx
            .refdata()
            .get(RefKind::VehicleBrand, &RefId::Id(b))?
            .is_none()
    {
        return Err(AppError::invalid(
            "brand_id",
            "NOT_FOUND",
            "Vehicle brand not found",
        ));
    }
    Ok(())
}

fn load(tx: &dyn Tx, kind: RefKind, id: &RefId) -> AppResult<RefEntry> {
    tx.refdata()
        .get(kind, id)?
        .ok_or_else(|| AppError::not_found(format!("{} not found", entity_type(kind))))
}

fn entry_code(e: &RefEntry) -> Option<String> {
    e.code.clone().or_else(|| Some(e.name.clone()))
}

fn entry_diff(before: &RefEntry, after: &RefEntry) -> Diff {
    let mut d = Diff::default();
    d.field("name", &before.name, &after.name);
    d.field("code", &before.code, &after.code);
    d.field("parent_id", &before.parent_id, &after.parent_id);
    d.field(
        "default_margin_bp",
        &before.default_margin_bp,
        &after.default_margin_bp,
    );
    d.field("short_code", &before.short_code, &after.short_code);
    d.field("brand_id", &before.brand_id, &after.brand_id);
    d.field("vehicle_type", &before.vehicle_type, &after.vehicle_type);
    d.field(
        "allows_decimal",
        &before.allows_decimal,
        &after.allows_decimal,
    );
    d.field("is_active", &before.is_active, &after.is_active);
    d
}

impl App {
    /// F03-FR-001: sorted and searchable; inactive entries only on request.
    pub fn refdata_list(
        &self,
        ctx: &Ctx,
        req: RefdataListRequest,
    ) -> AppResult<RefdataListResponse> {
        self.authorize(ctx, None)?;
        let q = req.query.as_deref().map(name_key).unwrap_or_default();
        let mut entries = self.read(|tx| {
            tx.refdata()
                .list(req.kind, req.include_inactive.unwrap_or(false))
        })?;
        if !q.is_empty() {
            entries.retain(|e| {
                name_key(&e.name).contains(&q)
                    || e.code.as_deref().is_some_and(|c| name_key(c).contains(&q))
                    || e.short_code
                        .as_deref()
                        .is_some_and(|c| name_key(c).contains(&q))
            });
        }
        Ok(RefdataListResponse { entries })
    }

    pub fn refdata_create(&self, ctx: &Ctx, req: RefdataCreateRequest) -> AppResult<RefEntry> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let values = normalise(req.kind, &req.fields)?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "refdata_create",
                actor.user_id,
                &at,
                || {
                    check_duplicates(tx, req.kind, &values, None)?;
                    check_links(tx, req.kind, &values, None)?;
                    let id = tx.refdata().insert(req.kind, &values, &at, actor.user_id)?;
                    let entry = load(tx, req.kind, &id)?;
                    let mut diff = Diff::default();
                    diff.set("name", &entry.name);
                    if let Some(c) = &entry.code {
                        diff.set("code", c);
                    }
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "refdata.created",
                        &entity_type(req.kind),
                    );
                    rec.entity_id = entry.id;
                    rec.entity_code = entry_code(&entry);
                    rec.diff_json = diff.to_json();
                    tx.audit().insert(&rec)?;
                    Ok(entry)
                },
            )
        })
    }

    /// F03-FR-002: a rename shows on every item that uses the entry.
    pub fn refdata_update(&self, ctx: &Ctx, req: RefdataUpdateRequest) -> AppResult<RefEntry> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let id = ref_id(req.kind, &req.key)?;
        let values = normalise(req.kind, &req.fields)?;
        if req.kind.keyed_by_code() && values.code.as_ref() != Some(&ref_code(&id)) {
            return Err(AppError::invalid(
                "code",
                "CODE_FIXED",
                "A unit code cannot change; create a new unit and merge",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            let before = load(tx, req.kind, &id)?;
            if let (Some(want), Some(have)) = (req.row_version, before.row_version)
                && want != have
            {
                return Err(AppError::stale(&entity_type(req.kind)));
            }
            check_duplicates(tx, req.kind, &values, Some(&id))?;
            check_links(tx, req.kind, &values, Some(&id))?;
            tx.refdata()
                .update(req.kind, &id, &values, &at, actor.user_id)?;
            let mut after = load(tx, req.kind, &id)?;
            let mut diff = entry_diff(&before, &after);
            // Moving a model to another brand re-brands its fitments (F03-BR-004).
            if req.kind == RefKind::VehicleModel
                && before.brand_id != after.brand_id
                && let (Some(model), Some(brand)) = (after.id, after.brand_id)
            {
                let changed = tx.refdata().rebrand_model_fitments(model, brand)?;
                diff.field("brand", &before.brand_name, &after.brand_name);
                diff.set("fitments_changed", &changed);
                // The move may leave "all models" next to this one (F04-BR-006).
                let removed = tx.refdata().remove_covered_fitments(brand)?;
                if removed > 0 {
                    diff.set("fitments_removed", &removed);
                }
                after = load(tx, req.kind, &id)?;
            }
            if !diff.is_empty() {
                let mut rec = self.audit_record(
                    ctx,
                    actor.user_id,
                    "refdata.updated",
                    &entity_type(req.kind),
                );
                rec.entity_id = after.id;
                rec.entity_code = entry_code(&after);
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(after)
        })
    }

    /// F03-FR-003: hidden from pick-lists, still shown on existing items.
    pub fn refdata_deactivate(&self, ctx: &Ctx, req: RefdataKeyRequest) -> AppResult<RefEntry> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let id = ref_id(req.kind, &req.key)?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = load(tx, req.kind, &id)?;
            if before.is_active {
                tx.refdata()
                    .set_active(req.kind, &id, false, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &true, &false);
                let mut rec = self.audit_record(
                    ctx,
                    actor.user_id,
                    "refdata.deactivated",
                    &entity_type(req.kind),
                );
                rec.entity_id = before.id;
                rec.entity_code = entry_code(&before);
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            load(tx, req.kind, &id)
        })
    }

    /// F03-FR-007: back in the pick-lists, name and references unchanged.
    pub fn refdata_reactivate(&self, ctx: &Ctx, req: RefdataKeyRequest) -> AppResult<RefEntry> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let id = ref_id(req.kind, &req.key)?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = load(tx, req.kind, &id)?;
            if !before.is_active {
                tx.refdata()
                    .set_active(req.kind, &id, true, &at, actor.user_id)?;
                let mut diff = Diff::default();
                diff.field("is_active", &false, &true);
                let mut rec = self.audit_record(
                    ctx,
                    actor.user_id,
                    "refdata.reactivated",
                    &entity_type(req.kind),
                );
                rec.entity_id = before.id;
                rec.entity_code = entry_code(&before);
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            load(tx, req.kind, &id)
        })
    }

    /// F03-FR-003 / F03-AC-002: only an unused entry can be deleted.
    pub fn refdata_delete(&self, ctx: &Ctx, req: RefdataKeyRequest) -> AppResult<Empty> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let id = ref_id(req.kind, &req.key)?;
        self.write(|tx| {
            let before = load(tx, req.kind, &id)?;
            let usage = tx.refdata().usage(req.kind, &id)?;
            if usage.total > 0 {
                return Err(AppError::conflict(format!(
                    "\"{}\" is in use ({} references) and cannot be deleted; deactivate it instead",
                    before.name, usage.total
                ))
                .with_details(json!({ "reason": "IN_USE", "usage": usage })));
            }
            tx.refdata().delete(req.kind, &id)?;
            let mut diff = Diff::default();
            diff.set("name", &before.name);
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "refdata.deleted",
                &entity_type(req.kind),
            );
            rec.entity_id = before.id;
            rec.entity_code = entry_code(&before);
            rec.diff_json = diff.to_json();
            tx.audit().insert(&rec)?;
            Ok(Empty {})
        })
    }

    /// F03-FR-004: move every reference to the target and deactivate the
    /// source, in one transaction, recorded in the audit trail.
    pub fn refdata_merge(
        &self,
        ctx: &Ctx,
        req: RefdataMergeRequest,
    ) -> AppResult<RefdataMergeResponse> {
        let actor = self.authorize(ctx, Some(REFDATA_EDIT))?;
        let source = ref_id(req.kind, &req.source)?;
        let target = ref_id(req.kind, &req.target)?;
        if source == target {
            return Err(AppError::invalid(
                "target",
                "SAME_ENTRY",
                "Choose two different entries",
            ));
        }
        let at = self.now_iso();
        self.write(|tx| {
            let src = load(tx, req.kind, &source)?;
            let dst = load(tx, req.kind, &target)?;
            if !dst.is_active {
                return Err(AppError::invalid(
                    "target",
                    "INACTIVE",
                    "Merge into an active entry",
                ));
            }
            // A model's fitments are brand-specific: moving them to another
            // brand would silently re-brand every fitment (F03-FR-004).
            if req.kind == RefKind::VehicleModel && src.brand_id != dst.brand_id {
                return Err(
                    AppError::conflict("Models can only be merged within the same brand")
                        .with_details(serde_json::json!({ "reason": "BRAND_MISMATCH" })),
                );
            }
            if req.kind == RefKind::Category && dst.parent_id == src.id {
                return Err(AppError::invalid(
                    "target",
                    "INVALID_PARENT",
                    "Cannot merge a category into its own sub-category",
                ));
            }
            let merged = tx
                .refdata()
                .merge(req.kind, &source, &target, &at, actor.user_id)?;
            tx.refdata()
                .set_active(req.kind, &source, false, &at, actor.user_id)?;
            let removed = merged.duplicate_fitments_removed;
            let mut diff = Diff::default();
            diff.set("target_id", &dst.id);
            diff.set("target", &dst.name);
            diff.set("moved", &merged.moved.total);
            diff.set("duplicate_fitments_removed", &removed);
            let mut rec =
                self.audit_record(ctx, actor.user_id, "refdata.merged", &entity_type(req.kind));
            rec.entity_id = src.id;
            rec.entity_code = entry_code(&src);
            rec.summary = Some(if removed > 0 {
                format!(
                    "Merged \"{}\" into \"{}\"; {removed} duplicate fitment(s) removed",
                    src.name, dst.name
                )
            } else {
                format!("Merged \"{}\" into \"{}\"", src.name, dst.name)
            });
            rec.diff_json = diff.to_json();
            tx.audit().insert(&rec)?;
            Ok(RefdataMergeResponse {
                moved: merged.moved,
                duplicate_fitments_removed: removed,
                target: load(tx, req.kind, &target)?,
            })
        })
    }

    pub fn refdata_usage(&self, ctx: &Ctx, req: RefdataKeyRequest) -> AppResult<RefUsage> {
        self.authorize(ctx, None)?;
        let id = ref_id(req.kind, &req.key)?;
        self.read(|tx| {
            load(tx, req.kind, &id)?;
            tx.refdata().usage(req.kind, &id)
        })
    }
}

fn ref_code(id: &RefId) -> String {
    match id {
        RefId::Code(c) => c.clone(),
        RefId::Id(i) => i.to_string(),
    }
}
