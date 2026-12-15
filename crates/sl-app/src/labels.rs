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
    A4SheetRender, LabelView, RenderFormat, RenderJob, RenderedDoc, Renderer, TagSheetRender,
    TagView, ThermalLabelsRender,
};
use crate::settings::price_code_key_value;
use serde::{Deserialize, Serialize};
use sl_contract::dto::{
    Empty, LabelJob, LabelJobLine, LabelPreviewResponse, LabelPrintResponse, LabelTemplate,
    LabelTemplateKind, LabelTemplateUpdateRequest, LabelTemplatesResponse, LabelsDecodeRequest,
    LabelsDecodeResponse, LabelsJobFromItemsRequest, LabelsPreviewRequest, LabelsPrintRequest,
    LabelsReprintRequest,
};
use sl_contract::permissions::{LABELS_PRINT, SETTINGS_EDIT};
use sl_domain::barcode::internal_ean13;
use sl_domain::ids::ItemId;
use sl_domain::price_code::PriceCodeKey;

const MANAGER_ROLE: &str = "MANAGER";
const LABEL_DOC_TYPE: &str = "LABEL";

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
/// for an A4 sheet, `None` for a roll (thermal).
fn positions_per_sheet(template: &LabelTemplate) -> Option<i64> {
    match template.kind {
        LabelTemplateKind::DotMatrix => template
            .layout
            .get("positions_per_sheet")
            .and_then(serde_json::Value::as_i64),
        LabelTemplateKind::A4Sheet => {
            let rows = template
                .layout
                .get("rows")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            let cols = template
                .layout
                .get("columns")
                .and_then(serde_json::Value::as_i64)
                .unwrap_or(0);
            (rows > 0 && cols > 0).then_some(rows * cols)
        }
        LabelTemplateKind::Thermal => None,
    }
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

/// Build and render a label job, returning the doc and the sheet position map.
#[allow(clippy::too_many_arguments)]
fn render_job(
    renderer: &dyn Renderer,
    template: &LabelTemplate,
    header: &crate::render::CompanyHeader,
    key: &str,
    start_position: i64,
    lines: &[LabelJobLineRow],
) -> AppResult<(RenderedDoc, Vec<i64>, i64)> {
    let count = lines.iter().map(|l| l.qty).sum::<i64>();
    let per_sheet = positions_per_sheet(template);
    let used = used_positions(start_position, count, per_sheet);
    let next = advance_position(start_position, count, per_sheet);

    let values: Vec<PrintedValues> = lines
        .iter()
        .flat_map(|l| {
            let v = parse_printed(&l.printed_values_json);
            std::iter::repeat_with(move || v.clone()).take(l.qty as usize)
        })
        .collect::<Result<Vec<_>, _>>()?;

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
    Ok((doc, used, next))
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
            if let Some(layout) = &req.layout
                && !layout.is_object()
            {
                return Err(AppError::invalid(
                    "layout",
                    "INVALID_LAYOUT",
                    "The layout must be a JSON object",
                ));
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
                    let template = tx
                        .labels()
                        .template_by_id(req.template_id)?
                        .ok_or_else(|| AppError::not_found("Label template not found"))?;
                    let wants_barcode = template_has_barcode(&template);

                    let mut lines = Vec::new();
                    let mut total = 0i64;
                    for entry in &req.items {
                        if entry.qty <= 0 {
                            return Err(AppError::invalid(
                                "qty",
                                "NEGATIVE",
                                "Label quantity must be at least 1",
                            ));
                        }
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
                        total += entry.qty;
                    }

                    let job_id = tx.labels().insert_job(&NewLabelJob {
                        template_id: template.id,
                        user_id: actor.user_id,
                        source_type: req.source_type.as_deref().unwrap_or("ITEMS"),
                        source_id: req.source_id,
                        start_position: 1,
                        total_labels: total,
                        printer_profile_id: None,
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
            let start = req
                .start_position
                .unwrap_or(tx.labels().next_position(row.template_id)?);
            let (doc, used, next) = render_job(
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
                format: match doc.format {
                    RenderFormat::Text => sl_contract::print::RenderFormat::Text,
                    RenderFormat::Svg => sl_contract::print::RenderFormat::Svg,
                },
                content: doc.content,
                start_position: start,
                used_positions: used,
                next_position: next,
            })
        })
    }

    /// F14-FR-004/006: print a job, advancing the sheet state (F14-AC-003) and
    /// writing the print log (F19-FR-009).
    pub fn labels_print(
        &self,
        ctx: &Ctx,
        req: LabelsPrintRequest,
    ) -> AppResult<LabelPrintResponse> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        self.write(|tx| {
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
                    let template = tx
                        .labels()
                        .template_by_id(row.template_id)?
                        .ok_or_else(|| AppError::not_found("Label template not found"))?;
                    let lines = tx.labels().job_lines(row.id)?;
                    let key = price_code_key_value(&tx.settings().overrides()?);
                    let header = company_header(&tx.company().get()?.unwrap_or_default());
                    let start = req
                        .start_position
                        .unwrap_or(tx.labels().next_position(row.template_id)?);
                    let (_doc, _used, next) = render_job(
                        self.renderer.as_ref(),
                        &template,
                        &header,
                        &key,
                        start,
                        &lines,
                    )?;

                    tx.labels().set_next_position(row.template_id, next)?;
                    tx.labels().mark_printed(row.id, &at)?;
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

                    let updated = tx
                        .labels()
                        .job(row.id)?
                        .ok_or_else(|| AppError::internal("job vanished"))?;
                    Ok(LabelPrintResponse {
                        job: job_to_dto(tx, &updated)?,
                        printed_labels: updated.total_labels,
                        next_position: next,
                    })
                },
            )
        })
    }

    /// F14-FR-006: reprint a past job; does not advance the sheet state.
    pub fn labels_reprint(
        &self,
        ctx: &Ctx,
        req: LabelsReprintRequest,
    ) -> AppResult<LabelPrintResponse> {
        let actor = self.authorize(ctx, Some(LABELS_PRINT))?;
        let at = self.now_iso();
        self.write(|tx| {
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
            let (_doc, _used, next) = render_job(
                self.renderer.as_ref(),
                &template,
                &header,
                &key,
                row.start_position,
                &lines,
            )?;
            tx.print_log().insert(&NewPrintLog {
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
            Ok(LabelPrintResponse {
                job: job_to_dto(tx, &row)?,
                printed_labels: row.total_labels,
                next_position: next,
            })
        })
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
