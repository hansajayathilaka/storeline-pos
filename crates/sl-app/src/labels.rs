//! F14 price tags and barcode labels: templates, jobs, preview, print, reprint
//! and the decode helper (backend plan §6.2). Jobs are persisted; the rendered
//! output comes from the [`crate::render::Renderer`] port.

use crate::app::{App, Diff, idempotent};
use crate::auth::OWNER_ROLE;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::{LabelJobLineRow, LabelJobRow, NewLabelJob, NewLabelJobLine, NewPrintLog, Tx};
use crate::print::company_header;
use crate::render::{
    A4SheetRender, LabelView, RenderFormat, RenderJob, RenderedDoc, Renderer, SinkJob,
    TagSheetRender, TagView, ThermalLabelsRender,
};
use crate::settings::price_code_key_value;
use serde::{Deserialize, Serialize};
use sl_contract::dto::{
    Empty, GrnStatus, LabelJob, LabelJobLine, LabelPreviewResponse, LabelPrintResponse,
    LabelTemplate, LabelTemplateKind, LabelTemplateUpdateRequest, LabelTemplatesResponse,
    LabelsDecodeRequest, LabelsDecodeResponse, LabelsJobFromGrnRequest, LabelsJobFromItemsRequest,
    LabelsPreviewRequest, LabelsPrintRequest, LabelsReprintRequest,
};
use sl_contract::permissions::{LABELS_PRINT, SETTINGS_EDIT};
use sl_domain::barcode::internal_ean13;
use sl_domain::ids::ItemId;
use sl_domain::price_code::PriceCodeKey;

const MANAGER_ROLE: &str = "MANAGER";
const LABEL_DOC_TYPE: &str = "LABEL";

/// Most labels of one item in one job line.
pub const MAX_LABELS_PER_LINE: i64 = 1_000;
/// Most labels in one job.
pub const MAX_LABELS_PER_JOB: i64 = 5_000;
/// Most lines in one job.
pub const MAX_JOB_LINES: usize = 500;

/// Renderer defaults for the tag sheet and the A4 sheet; the position maths
/// here must agree with them.
const DEFAULT_TAG_POSITIONS: i64 = 55;
const DEFAULT_A4_ROWS: i64 = 8;
const DEFAULT_A4_COLUMNS: i64 = 3;

/// The values resolved per label line at job creation, stored in
/// `label_job_lines.printed_values_json` (F14 §6).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
struct PrintedValues {
    code: String,
    description: String,
    #[serde(default)]
    selling_price: i64,
    #[serde(default)]
    cost: i64,
    #[serde(default)]
    model: String,
    #[serde(default)]
    supplier_short_name: String,
    #[serde(default)]
    bin: String,
    #[serde(default)]
    barcode: Option<String>,
}

/// Whether a template renders a barcode (F14-BR-003: dot-matrix is text-only).
fn template_has_barcode(template: &LabelTemplate) -> bool {
    match template.kind {
        LabelTemplateKind::DotMatrix => false,
        LabelTemplateKind::A4Sheet | LabelTemplateKind::Thermal => template
            .layout
            .get("barcode")
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(false),
    }
}

/// Positions per sheet: `positions_per_sheet` for the tag sheet, `rows × columns`
/// for an A4 sheet, `None` for a roll (thermal). Missing keys take the
/// renderer's defaults.
fn positions_per_sheet(template: &LabelTemplate) -> Option<i64> {
    let get = |key: &str, default: i64| {
        template
            .layout
            .get(key)
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(default)
    };
    match template.kind {
        LabelTemplateKind::DotMatrix => Some(get("positions_per_sheet", DEFAULT_TAG_POSITIONS)),
        LabelTemplateKind::A4Sheet => {
            let rows = get("rows", DEFAULT_A4_ROWS);
            let cols = get("columns", DEFAULT_A4_COLUMNS);
            rows.checked_mul(cols).filter(|n| *n > 0)
        }
        LabelTemplateKind::Thermal => None,
    }
}

/// The start position to use: the caller's, else the saved next position of the
/// template. Rolls have no positions (always 1). A position outside the sheet
/// is refused (F14-FR-004).
fn resolve_start(
    requested: Option<i64>,
    stored_next: i64,
    per_sheet: Option<i64>,
) -> AppResult<i64> {
    let Some(per) = per_sheet else {
        return match requested {
            None | Some(1) => Ok(1),
            Some(_) => Err(AppError::invalid(
                "start_position",
                "OUT_OF_RANGE",
                "A label roll has no start position",
            )),
        };
    };
    let start = match requested {
        Some(r) => r,
        // The saved position can be stale if the layout shrank; start over.
        None if (1..=per).contains(&stored_next) => stored_next,
        None => 1,
    };
    if (1..=per).contains(&start) {
        Ok(start)
    } else {
        Err(AppError::invalid(
            "start_position",
            "OUT_OF_RANGE",
            format!("The start position must be between 1 and {per}"),
        ))
    }
}

/// Check one job line quantity (F14-FR-001).
fn check_line_qty(qty: i64) -> AppResult<()> {
    if qty <= 0 {
        return Err(AppError::invalid(
            "qty",
            "NEGATIVE",
            "Label quantity must be at least 1",
        ));
    }
    if qty > MAX_LABELS_PER_LINE {
        return Err(AppError::invalid(
            "qty",
            "TOO_MANY",
            format!("At most {MAX_LABELS_PER_LINE} labels of one item"),
        ));
    }
    Ok(())
}

/// Sum of line quantities, checked and capped at [`MAX_LABELS_PER_JOB`].
fn checked_total(quantities: impl IntoIterator<Item = i64>) -> AppResult<i64> {
    let mut total = 0i64;
    for q in quantities {
        check_line_qty(q)?;
        total = total
            .checked_add(q)
            .filter(|t| *t <= MAX_LABELS_PER_JOB)
            .ok_or_else(|| {
                AppError::invalid(
                    "qty",
                    "TOO_MANY",
                    format!("At most {MAX_LABELS_PER_JOB} labels in one job"),
                )
            })?;
    }
    Ok(total)
}

fn layout_int(
    layout: &serde_json::Value,
    key: &str,
    default: i64,
    range: std::ops::RangeInclusive<i64>,
) -> AppResult<()> {
    let v = match layout.get(key) {
        None | Some(serde_json::Value::Null) => default,
        Some(v) => v.as_i64().ok_or_else(|| {
            AppError::invalid(
                "layout",
                "INVALID_LAYOUT",
                format!("`{key}` must be a whole number"),
            )
        })?,
    };
    if range.contains(&v) {
        Ok(())
    } else {
        Err(AppError::invalid(
            "layout",
            "INVALID_LAYOUT",
            format!(
                "`{key}` must be between {} and {}",
                range.start(),
                range.end()
            ),
        ))
    }
}

fn layout_flag(layout: &serde_json::Value, key: &str) -> AppResult<()> {
    match layout.get(key) {
        None | Some(serde_json::Value::Bool(_)) => Ok(()),
        Some(_) => Err(AppError::invalid(
            "layout",
            "INVALID_LAYOUT",
            format!("`{key}` must be true or false"),
        )),
    }
}

fn layout_fields(layout: &serde_json::Value) -> AppResult<()> {
    match layout.get("fields") {
        None => Ok(()),
        Some(serde_json::Value::Array(a)) if a.iter().all(serde_json::Value::is_string) => Ok(()),
        Some(_) => Err(AppError::invalid(
            "layout",
            "INVALID_LAYOUT",
            "`fields` must be a list of names",
        )),
    }
}

fn layout_mm(layout: &serde_json::Value, key: &str, default: f64, max: f64) -> AppResult<()> {
    let v = match layout.get(key) {
        None => default,
        Some(v) => v.as_f64().ok_or_else(|| {
            AppError::invalid(
                "layout",
                "INVALID_LAYOUT",
                format!("`{key}` must be a number"),
            )
        })?,
    };
    if v > 0.0 && v <= max {
        Ok(())
    } else {
        Err(AppError::invalid(
            "layout",
            "INVALID_LAYOUT",
            format!("`{key}` is out of range"),
        ))
    }
}

/// F19-FR-007: a layout must hold what the renderer and the position maths rely
/// on, so a bad edit cannot break printing later.
fn validate_layout(kind: LabelTemplateKind, layout: &serde_json::Value) -> AppResult<()> {
    if !layout.is_object() {
        return Err(AppError::invalid(
            "layout",
            "INVALID_LAYOUT",
            "The layout must be a JSON object",
        ));
    }
    match kind {
        LabelTemplateKind::DotMatrix => {
            layout_int(
                layout,
                "positions_per_sheet",
                DEFAULT_TAG_POSITIONS,
                1..=500,
            )?;
            layout_int(layout, "tags_across", 5, 1..=20)?;
            layout_int(layout, "tag_width", 27, 1..=80)?;
            layout_int(layout, "printer_columns", 136, 40..=200)?;
            layout_int(layout, "gutter", 0, 0..=10)?;
            // The tag has four text lines (F14-FR-003).
            layout_int(layout, "lines_per_tag", 4, 1..=4)?;
            layout_int(layout, "row_pitch_lines", 6, 1..=20)?;
            layout_int(layout, "top_margin_lines", 0, 0..=20)?;
            layout_flag(layout, "condensed")?;
        }
        LabelTemplateKind::A4Sheet => {
            layout_int(layout, "rows", DEFAULT_A4_ROWS, 1..=20)?;
            layout_int(layout, "columns", DEFAULT_A4_COLUMNS, 1..=10)?;
            layout_mm(layout, "label_width_mm", 60.0, 210.0)?;
            layout_mm(layout, "label_height_mm", 35.0, 297.0)?;
            layout_fields(layout)?;
            layout_flag(layout, "barcode")?;
            if let Some(m) = layout.get("margins_mm") {
                let ok = m.as_array().is_some_and(|a| {
                    a.len() == 4
                        && a.iter()
                            .all(|v| v.as_f64().is_some_and(|x| (0.0..=100.0).contains(&x)))
                });
                if !ok {
                    return Err(AppError::invalid(
                        "layout",
                        "INVALID_LAYOUT",
                        "`margins_mm` must be four numbers: top, right, bottom, left",
                    ));
                }
            }
        }
        LabelTemplateKind::Thermal => {
            layout_int(layout, "width_chars", 42, 20..=80)?;
            layout_fields(layout)?;
            layout_flag(layout, "barcode")?;
        }
    }
    Ok(())
}

/// The next free position after printing `count` labels from `start` on a sheet
/// of `per_sheet` positions (wraps around; F14-AC-003).
fn advance_position(start: i64, count: i64, per_sheet: Option<i64>) -> i64 {
    let end = start + count;
    match per_sheet {
        Some(p) if p > 0 => (end - 1) % p + 1,
        _ => end,
    }
}

/// The 1-based sheet positions `count` labels from `start` occupy.
fn used_positions(start: i64, count: i64, per_sheet: Option<i64>) -> Vec<i64> {
    (0..count)
        .map(|i| match per_sheet {
            Some(p) if p > 0 => (start + i - 1) % p + 1,
            _ => start + i,
        })
        .collect()
}

fn first_model_name(item: &crate::ports::ItemRow) -> String {
    for f in &item.fitments {
        if let Some(name) = f.vehicle_model_name.as_deref() {
            return name.to_string();
        }
    }
    String::new()
}

/// Resolve the barcode for a label: the item's own barcode, otherwise a newly
/// generated internal EAN-13 (F14-FR-007), persisted so it stays stable.
fn resolve_barcode(
    tx: &dyn Tx,
    item: &crate::ports::ItemRow,
    wants_barcode: bool,
) -> AppResult<Option<String>> {
    if !wants_barcode {
        return Ok(None);
    }
    if let Some(b) = item.barcodes.first() {
        return Ok(Some(b.clone()));
    }
    let ean = internal_ean13(ItemId::new(item.id)).map_err(|_| {
        AppError::invalid("item_id", "OUT_OF_RANGE", "Item id is out of barcode range")
    })?;
    if tx.items().find_id_by_barcode(&ean)?.is_none() {
        tx.items().add_barcode(item.id, &ean, "INTERNAL")?;
    }
    Ok(Some(ean))
}

fn job_to_dto(tx: &dyn Tx, row: &LabelJobRow) -> AppResult<LabelJob> {
    let lines = tx
        .labels()
        .job_lines(row.id)?
        .into_iter()
        .map(|l| {
            let code = tx
                .items()
                .get(l.item_id)?
                .map(|i| i.code)
                .unwrap_or_default();
            Ok(LabelJobLine {
                line_no: l.line_no,
                item_id: l.item_id,
                item_code: code,
                qty: l.qty,
            })
        })
        .collect::<AppResult<Vec<_>>>()?;
    Ok(LabelJob {
        id: row.id,
        created_at: row.created_at.clone(),
        user_id: row.user_id,
        template_id: row.template_id,
        template_name: row.template_name.clone(),
        source_type: row.source_type.clone(),
        source_id: row.source_id,
        start_position: row.start_position,
        total_labels: row.total_labels,
        printed_at: row.printed_at.clone(),
        printer_profile_id: row.printer_profile_id,
        status: row.status.clone(),
        lines,
    })
}

fn parse_printed(values: &Option<String>) -> AppResult<PrintedValues> {
    match values {
        Some(json) => {
            serde_json::from_str(json).map_err(|e| AppError::internal(format!("label values: {e}")))
        }
        None => Ok(PrintedValues {
            code: String::new(),
            description: String::new(),
            selling_price: 0,
            cost: 0,
            model: String::new(),
            supplier_short_name: String::new(),
            bin: String::new(),
            barcode: None,
        }),
    }
}

/// A delivery that failed, kept to write the `FAILED` print-log row after the
/// print transaction has rolled back.
struct FailedPrint {
    job_id: i64,
    template_version: i64,
    printer_profile_id: Option<i64>,
    /// True for a reprint, so the FAILED row is logged as a reprint too.
    is_reprint: bool,
    message: String,
}

/// A rendered label job.
struct RenderedJob {
    doc: RenderedDoc,
    /// Sheet positions (1-based, within their sheet) the labels occupy.
    used: Vec<i64>,
    /// The next free position after this job.
    next: i64,
    /// Labels rendered (the sum of the line quantities).
    count: i64,
}

/// Build and render a label job from `start_position` (already validated
/// against the template by [`resolve_start`]).
fn render_job(
    renderer: &dyn Renderer,
    template: &LabelTemplate,
    header: &crate::render::CompanyHeader,
    key: &str,
    start_position: i64,
    lines: &[LabelJobLineRow],
) -> AppResult<RenderedJob> {
    let count = checked_total(lines.iter().map(|l| l.qty))?;
    let per_sheet = positions_per_sheet(template);
    let used = used_positions(start_position, count, per_sheet);
    let next = if per_sheet.is_some() {
        advance_position(start_position, count, per_sheet)
    } else {
        1
    };

    let mut values: Vec<PrintedValues> = Vec::new();
    for l in lines {
        let v = parse_printed(&l.printed_values_json)?;
        for _ in 0..l.qty {
            values.push(v.clone());
        }
    }

    let job = match template.kind {
        LabelTemplateKind::DotMatrix => RenderJob::TagSheet(TagSheetRender {
            header: header.clone(),
            tags: values
                .iter()
                .map(|v| TagView {
                    code: v.code.clone(),
                    selling_price: v.selling_price,
                    cost: v.cost,
                    model: v.model.clone(),
                    supplier_short_name: v.supplier_short_name.clone(),
                    bin: v.bin.clone(),
                })
                .collect(),
            layout: template.layout.clone(),
            price_code_key: key.to_string(),
            start_position,
        }),
        LabelTemplateKind::A4Sheet => RenderJob::A4Sheet(A4SheetRender {
            labels: values
                .iter()
                .map(|v| LabelView {
                    code: v.code.clone(),
                    description: v.description.clone(),
                    selling_price: v.selling_price,
                    barcode: v.barcode.clone(),
                })
                .collect(),
            layout: template.layout.clone(),
            start_position,
        }),
        LabelTemplateKind::Thermal => RenderJob::ThermalLabels(ThermalLabelsRender {
            labels: values
                .iter()
                .map(|v| LabelView {
                    code: v.code.clone(),
                    description: v.description.clone(),
                    selling_price: v.selling_price,
                    barcode: v.barcode.clone(),
                })
                .collect(),
            layout: template.layout.clone(),
        }),
    };
    let doc = renderer.render(&job)?;
    Ok(RenderedJob {
        doc,
        used,
        next,
        count,
    })
}

fn contract_format(f: RenderFormat) -> sl_contract::print::RenderFormat {
    match f {
        RenderFormat::Text => sl_contract::print::RenderFormat::Text,
        RenderFormat::Svg => sl_contract::print::RenderFormat::Svg,
    }
}

impl App {
    /// F14-FR-003: the built-in templates, visible to any logged-in user.
    pub fn label_templates_list(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<LabelTemplatesResponse> {
        self.authorize(ctx, None)?;
        let templates = self.read(|tx| tx.labels().templates())?;
        Ok(LabelTemplatesResponse { templates })
    }

    /// F19-FR-007 (owner): rename a template, change its layout or default flag.
    pub fn label_templates_update(
        &self,
        ctx: &Ctx,
        req: LabelTemplateUpdateRequest,
    ) -> AppResult<LabelTemplate> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .labels()
                .template_by_id(req.id)?
                .ok_or_else(|| AppError::not_found("Label template not found"))?;
            if let Some(layout) = &req.layout {
                validate_layout(before.kind, layout)?;
            }
            let patch = crate::ports::LabelTemplatePatch {
                name: req.name.clone(),
                layout_json: req.layout.as_ref().map(|v| v.to_string()),
                is_default: req.is_default,
            };
            tx.labels()
                .update_template(req.id, &patch, &at, actor.user_id)?;
            let mut diff = Diff::default();
            if let Some(name) = &req.name {
                diff.field("name", &before.name, name);
            }
            if let Some(layout) = &req.layout {
                diff.field("layout", &before.layout, layout);
            }
            if let Some(d) = req.is_default {
                diff.field("is_default", &before.is_default, &d);
            }
            if !diff.is_empty() {
                let mut rec = self.audit_record(
                    ctx,
                    actor.user_id,
                    "label.template.updated",
                    "label_template",
                );
                rec.entity_id = Some(req.id);
                rec.entity_code = Some(before.name.clone());
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            tx.labels()
                .template_by_id(req.id)?
                .ok_or_else(|| AppError::internal("template vanished"))
        })
    }

    /// F14-FR-001/002: build a label job from a selection of items.
    pub fn labels_job_from_items(
        &self,
        ctx: &Ctx,
        req: LabelsJobFromItemsRequest,
    ) -> AppResult<LabelJob> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "labels_job_from_items",
                actor.user_id,
                &at,
                || {
                    if req.items.is_empty() {
                        return Err(AppError::invalid(
                            "items",
                            "REQUIRED",
                            "Choose at least one item",
                        ));
                    }
                    if req.items.len() > MAX_JOB_LINES {
                        return Err(AppError::invalid(
                            "items",
                            "TOO_MANY",
                            format!("At most {MAX_JOB_LINES} items in one job"),
                        ));
                    }
                    // Checked before any lookup or write.
                    let total = checked_total(req.items.iter().map(|e| e.qty))?;
                    let template = tx
                        .labels()
                        .template_by_id(req.template_id)?
                        .ok_or_else(|| AppError::not_found("Label template not found"))?;
                    let wants_barcode = template_has_barcode(&template);

                    let mut lines = Vec::new();
                    for entry in &req.items {
                        let item = tx
                            .items()
                            .get(entry.item_id)?
                            .ok_or_else(|| AppError::not_found("Item not found"))?;
                        let supplier = match item.preferred_supplier_id {
                            Some(id) => tx.suppliers().get(id)?,
                            None => None,
                        };
                        let barcode = resolve_barcode(tx, &item, wants_barcode)?;
                        let model = first_model_name(&item);
                        let values = PrintedValues {
                            code: item.code.clone(),
                            description: item.description.clone(),
                            selling_price: item.selling_price,
                            cost: item.last_cost,
                            model,
                            supplier_short_name: supplier.map(|s| s.short_name).unwrap_or_default(),
                            bin: item.bin_location.clone().unwrap_or_default(),
                            barcode,
                        };
                        let json = serde_json::to_string(&values)?;
                        lines.push((entry.item_id, entry.qty, json));
                    }

                    let job_id = tx.labels().insert_job(&NewLabelJob {
                        template_id: template.id,
                        user_id: actor.user_id,
                        source_type: req.source_type.as_deref().unwrap_or("ITEMS"),
                        source_id: req.source_id,
                        start_position: 1,
                        total_labels: total,
                        printer_profile_id: None,
                        requested_start_position: None,
                        at: &at,
                    })?;
                    for (i, (item_id, qty, json)) in lines.into_iter().enumerate() {
                        tx.labels().insert_job_line(&NewLabelJobLine {
                            job_id,
                            line_no: (i as i64) + 1,
                            item_id,
                            qty,
                            printed_values_json: &json,
                        })?;
                    }

                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "label.job.created", "label_job");
                    rec.entity_id = Some(job_id);
                    rec.summary = Some(format!("{} labels", total));
                    tx.audit().insert(&rec)?;

                    let row = tx
                        .labels()
                        .job(job_id)?
                        .ok_or_else(|| AppError::internal("job vanished"))?;
                    job_to_dto(tx, &row)
                },
            )
        })
    }

    /// F14-FR-001: build a label job from a posted GRN. Each GRN line defaults to its
    /// `label_qty`; `lines` overrides quantities by `line_no` (0 leaves a line out).
    /// Reads the GRN only: nothing on the GRN changes.
    pub fn labels_job_from_grn(
        &self,
        ctx: &Ctx,
        req: LabelsJobFromGrnRequest,
    ) -> AppResult<LabelJob> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "labels_job_from_grn",
                actor.user_id,
                &at,
                || {
                    let grn = crate::purchasing::grn_detail(tx, req.grn_id, false)?;
                    if grn.status != GrnStatus::Posted {
                        return Err(AppError::conflict(
                            "Labels can be made only from a posted GRN",
                        ));
                    }
                    let template = tx
                        .labels()
                        .template_by_id(req.template_id)?
                        .ok_or_else(|| AppError::not_found("Label template not found"))?;
                    // Selected lines: the GRN's label quantities, or the overrides by line.
                    let mut selected: Vec<(i64, i64)> = Vec::new();
                    match &req.lines {
                        None => {
                            for l in &grn.lines {
                                if l.label_qty > 0 {
                                    selected.push((l.item_id, l.label_qty));
                                }
                            }
                        }
                        Some(overrides) => {
                            for o in overrides {
                                let line = grn
                                    .lines
                                    .iter()
                                    .find(|l| l.line_no == o.line_no)
                                    .ok_or_else(|| {
                                        AppError::invalid(
                                            "lines",
                                            "NOT_FOUND",
                                            format!("GRN line {} not found", o.line_no),
                                        )
                                    })?;
                                if o.qty == 0 {
                                    continue;
                                }
                                selected.push((line.item_id, o.qty));
                            }
                        }
                    }
                    if selected.is_empty() {
                        return Err(AppError::invalid(
                            "lines",
                            "REQUIRED",
                            "Choose at least one label to print",
                        ));
                    }
                    if selected.len() > MAX_JOB_LINES {
                        return Err(AppError::invalid(
                            "lines",
                            "TOO_MANY",
                            format!("At most {MAX_JOB_LINES} lines in one job"),
                        ));
                    }
                    // Checked before any lookup or write.
                    for (_, qty) in &selected {
                        check_line_qty(*qty)?;
                    }
                    let total = checked_total(selected.iter().map(|(_, q)| *q))?;
                    // Checked now so a bad position is refused before the job exists.
                    resolve_start(req.start_position, 1, positions_per_sheet(&template))?;
                    let wants_barcode = template_has_barcode(&template);

                    let mut lines = Vec::new();
                    for (item_id, qty) in &selected {
                        let item = tx
                            .items()
                            .get(*item_id)?
                            .ok_or_else(|| AppError::not_found("Item not found"))?;
                        let supplier = match item.preferred_supplier_id {
                            Some(id) => tx.suppliers().get(id)?,
                            None => None,
                        };
                        let barcode = resolve_barcode(tx, &item, wants_barcode)?;
                        let values = PrintedValues {
                            code: item.code.clone(),
                            description: item.description.clone(),
                            selling_price: item.selling_price,
                            cost: item.last_cost,
                            model: first_model_name(&item),
                            supplier_short_name: supplier.map(|s| s.short_name).unwrap_or_default(),
                            bin: item.bin_location.clone().unwrap_or_default(),
                            barcode,
                        };
                        let json = serde_json::to_string(&values)?;
                        lines.push((*item_id, *qty, json));
                    }

                    let job_id = tx.labels().insert_job(&NewLabelJob {
                        template_id: template.id,
                        user_id: actor.user_id,
                        source_type: "GRN",
                        source_id: Some(grn.id),
                        start_position: 1,
                        total_labels: total,
                        printer_profile_id: None,
                        requested_start_position: req.start_position,
                        at: &at,
                    })?;
                    for (i, (item_id, qty, json)) in lines.into_iter().enumerate() {
                        tx.labels().insert_job_line(&NewLabelJobLine {
                            job_id,
                            line_no: (i as i64) + 1,
                            item_id,
                            qty,
                            printed_values_json: &json,
                        })?;
                    }

                    let mut rec =
                        self.audit_record(ctx, actor.user_id, "label.job.created", "label_job");
                    rec.entity_id = Some(job_id);
                    rec.summary = Some(format!("{total} labels from GRN"));
                    tx.audit().insert(&rec)?;

                    let row = tx
                        .labels()
                        .job(job_id)?
                        .ok_or_else(|| AppError::internal("job vanished"))?;
                    job_to_dto(tx, &row)
                },
            )
        })
    }

    /// F14-FR-006: preview a job, showing the position map for sheet templates.
    pub fn labels_preview(
        &self,
        ctx: &Ctx,
        req: LabelsPreviewRequest,
    ) -> AppResult<LabelPreviewResponse> {
        self.authorize(ctx, Some(LABELS_PRINT))?;
        self.read(|tx| {
            let row = tx
                .labels()
                .job(req.job_id)?
                .ok_or_else(|| AppError::not_found("Label job not found"))?;
            let template = tx
                .labels()
                .template_by_id(row.template_id)?
                .ok_or_else(|| AppError::not_found("Label template not found"))?;
            let lines = tx.labels().job_lines(row.id)?;
            let key = price_code_key_value(&tx.settings().overrides()?);
            let header = company_header(&tx.company().get()?.unwrap_or_default());
            let start = resolve_start(
                req.start_position,
                tx.labels().next_position(row.template_id)?,
                positions_per_sheet(&template),
            )?;
            let rendered = render_job(
                self.renderer.as_ref(),
                &template,
                &header,
                &key,
                start,
                &lines,
            )?;
            Ok(LabelPreviewResponse {
                job_id: row.id,
                template_id: row.template_id,
                format: contract_format(rendered.doc.format),
                content: rendered.doc.content,
                pages: i64::from(rendered.doc.pages),
                start_position: start,
                used_positions: rendered.used,
                next_position: rendered.next,
            })
        })
    }

    /// F14-FR-004/006: print a job, advancing the sheet state (F14-AC-003) and
    /// writing the print log (F19-FR-009).
    ///
    /// The rendered output goes to the print sink inside the transaction, as
    /// its last step: when delivery fails nothing commits (the job stays
    /// unprinted, the sheet position does not move) and a `FAILED` print-log
    /// row is written separately. A job prints once; printing it again is a
    /// reprint ([`App::labels_reprint`]).
    ///
    /// Trade-off (accepted for v1): delivery happens before commit, so a
    /// delivery that succeeds followed by a failed commit (disk full, crash)
    /// leaves labels on paper with no record, and the job is still `DRAFT`, so
    /// a retry prints it again. The alternative, committing first, would
    /// record a job as printed when nothing came out of the printer, which is
    /// worse for a shop: a duplicate sheet is cheaper than a silent gap. A
    /// `PENDING` log row settled after commit would narrow the window and is
    /// left for a later slice.
    pub fn labels_print(
        &self,
        ctx: &Ctx,
        req: LabelsPrintRequest,
    ) -> AppResult<LabelPrintResponse> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        let failed: std::cell::RefCell<Option<FailedPrint>> = std::cell::RefCell::new(None);
        let result = self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "labels_print",
                actor.user_id,
                &at,
                || {
                    let row = tx
                        .labels()
                        .job(req.job_id)?
                        .ok_or_else(|| AppError::not_found("Label job not found"))?;
                    if row.status == "PRINTED" {
                        return Err(AppError::conflict(
                            "This label job was already printed. Use reprint",
                        ));
                    }
                    let template = tx
                        .labels()
                        .template_by_id(row.template_id)?
                        .ok_or_else(|| AppError::not_found("Label template not found"))?;
                    let lines = tx.labels().job_lines(row.id)?;
                    let key = price_code_key_value(&tx.settings().overrides()?);
                    let header = company_header(&tx.company().get()?.unwrap_or_default());
                    let per_sheet = positions_per_sheet(&template);
                    let start = resolve_start(
                        req.start_position.or(row.requested_start_position),
                        tx.labels().next_position(row.template_id)?,
                        per_sheet,
                    )?;
                    let rendered = render_job(
                        self.renderer.as_ref(),
                        &template,
                        &header,
                        &key,
                        start,
                        &lines,
                    )?;

                    if per_sheet.is_some() {
                        tx.labels()
                            .set_next_position(row.template_id, rendered.next)?;
                    }
                    // The start position actually used is what a reprint lays out from.
                    tx.labels()
                        .mark_printed(row.id, &at, start, req.printer_profile_id)?;
                    tx.print_log().insert(&NewPrintLog {
                        doc_type: LABEL_DOC_TYPE,
                        doc_id: Some(row.id),
                        // `print_log.template_id` references `document_templates` (F19);
                        // label templates are tracked on `label_jobs.template_id` (F14).
                        template_id: None,
                        template_version: Some(template.version),
                        printer_profile_id: req.printer_profile_id,
                        user_id: actor.user_id,
                        copy_no: 1,
                        is_reprint: false,
                        at: &at,
                        status: "OK",
                        error: None,
                    })?;
                    let name = format!("label-job-{}", row.id);
                    if let Err(e) = self.print_sink.deliver(&SinkJob {
                        name: &name,
                        format: rendered.doc.format,
                        payloads: &rendered.doc.payloads,
                        printer_profile_id: req.printer_profile_id,
                    }) {
                        *failed.borrow_mut() = Some(FailedPrint {
                            job_id: row.id,
                            template_version: template.version,
                            printer_profile_id: req.printer_profile_id,
                            is_reprint: false,
                            message: e.message.clone(),
                        });
                        return Err(e);
                    }

                    let updated = tx
                        .labels()
                        .job(row.id)?
                        .ok_or_else(|| AppError::internal("job vanished"))?;
                    Ok(LabelPrintResponse {
                        job: job_to_dto(tx, &updated)?,
                        printed_labels: rendered.count,
                        pages: i64::from(rendered.doc.pages),
                        next_position: rendered.next,
                    })
                },
            )
        });
        if let Some(f) = failed.into_inner() {
            self.log_failed_label_print(actor.user_id, &f);
        }
        result
    }

    /// F14-FR-006: reprint a printed job from the start position it was printed
    /// at; does not advance the sheet state.
    pub fn labels_reprint(
        &self,
        ctx: &Ctx,
        req: LabelsReprintRequest,
    ) -> AppResult<LabelPrintResponse> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        let failed: std::cell::RefCell<Option<FailedPrint>> = std::cell::RefCell::new(None);
        let result = self.write(|tx| {
            let row = tx
                .labels()
                .job(req.job_id)?
                .ok_or_else(|| AppError::not_found("Label job not found"))?;
            if row.status != "PRINTED" {
                return Err(AppError::conflict(
                    "This label job has not been printed yet. Print it first",
                ));
            }
            let template = tx
                .labels()
                .template_by_id(row.template_id)?
                .ok_or_else(|| AppError::not_found("Label template not found"))?;
            let lines = tx.labels().job_lines(row.id)?;
            let key = price_code_key_value(&tx.settings().overrides()?);
            let header = company_header(&tx.company().get()?.unwrap_or_default());
            // The saved start can fall outside a sheet that was resized since the
            // print. Start over from position 1 (the same rule as a new print)
            // instead of failing every reprint with OUT_OF_RANGE.
            let per_sheet = positions_per_sheet(&template);
            let saved = match per_sheet {
                Some(per) if !(1..=per).contains(&row.start_position) => 1,
                _ => row.start_position,
            };
            let start = resolve_start(Some(saved), 1, per_sheet)?;
            let rendered = render_job(
                self.renderer.as_ref(),
                &template,
                &header,
                &key,
                start,
                &lines,
            )?;
            let log_id = tx.print_log().insert(&NewPrintLog {
                doc_type: LABEL_DOC_TYPE,
                doc_id: Some(row.id),
                template_id: None,
                template_version: Some(template.version),
                printer_profile_id: row.printer_profile_id,
                user_id: actor.user_id,
                copy_no: 1,
                is_reprint: true,
                at: &at,
                status: "OK",
                error: None,
            })?;
            let name = format!("label-job-{}-reprint-{log_id}", row.id);
            if let Err(e) = self.print_sink.deliver(&SinkJob {
                name: &name,
                format: rendered.doc.format,
                payloads: &rendered.doc.payloads,
                printer_profile_id: row.printer_profile_id,
            }) {
                *failed.borrow_mut() = Some(FailedPrint {
                    job_id: row.id,
                    template_version: template.version,
                    printer_profile_id: row.printer_profile_id,
                    is_reprint: true,
                    message: e.message.clone(),
                });
                return Err(e);
            }
            Ok(LabelPrintResponse {
                job: job_to_dto(tx, &row)?,
                printed_labels: rendered.count,
                pages: i64::from(rendered.doc.pages),
                next_position: rendered.next,
            })
        });
        if let Some(f) = failed.into_inner() {
            self.log_failed_label_print(actor.user_id, &f);
        }
        result
    }

    /// Record a failed delivery in the print log (F19-FR-009). Best effort: the
    /// caller already has the real error.
    fn log_failed_label_print(&self, user_id: i64, failed: &FailedPrint) {
        let at = self.now_iso();
        let _ = self.write(|tx| {
            tx.print_log()
                .insert(&NewPrintLog {
                    doc_type: LABEL_DOC_TYPE,
                    doc_id: Some(failed.job_id),
                    template_id: None,
                    template_version: Some(failed.template_version),
                    printer_profile_id: failed.printer_profile_id,
                    user_id,
                    copy_no: 1,
                    is_reprint: failed.is_reprint,
                    at: &at,
                    status: "FAILED",
                    error: Some(&failed.message),
                })
                .map(|_| ())
        });
    }

    /// F14-FR-008: decode a coded amount. Owner or Manager only (F14-AC-004).
    pub fn labels_decode(
        &self,
        ctx: &Ctx,
        req: LabelsDecodeRequest,
    ) -> AppResult<LabelsDecodeResponse> {
        let actor = self.authorize(ctx, None)?;
        let allowed = actor
            .roles
            .iter()
            .any(|r| r == OWNER_ROLE || r == MANAGER_ROLE);
        if !allowed {
            return Err(AppError::forbidden(
                "Only the Owner or a Manager can decode a price code",
            ));
        }
        let key = price_code_key_value(&self.read(|tx| tx.settings().overrides())?);
        let key =
            PriceCodeKey::parse(&key).map_err(|_| AppError::internal("invalid price code key"))?;
        let amount = key
            .decode(req.code.trim())
            .map_err(|e| AppError::invalid("code", "INVALID_CODE", format!("Price code: {e}")))?;
        let rupees = amount.cents() / 100;
        let cents = amount.cents() % 100;
        Ok(LabelsDecodeResponse {
            amount: amount.cents(),
            text: format!("Rs {rupees}.{cents:02}"),
        })
    }
}
