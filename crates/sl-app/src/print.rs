//! F19 printing: the single print pipeline for every document type, preview,
//! the print log, document templates (versioned), and printer profiles/mapping
//! (F02-FR-004).
//!
//! Printing a posted document (F19-FR-001..010):
//! 1. the template and printer are resolved (user override, shop default, built-in);
//! 2. each counted copy is rendered with its copy number (`COPY n` on a reprint);
//! 3. one `print_log` row per copy is written, then the output is delivered to the
//!    print sink as the last step of the transaction;
//! 4. when delivery succeeds the copies are counted on the document; when it fails
//!    the transaction rolls back (nothing counted, nothing logged as printed) and a
//!    `FAILED` row is written separately. Posting is never touched.

use crate::app::{App, idempotent};
use crate::ctx::{Actor, Ctx};
use crate::documents::{self, DocState, Loaded};
use crate::error::{AppError, AppResult};
use crate::ports::{NewDocumentTemplate, NewPrintLog, Tx};
use crate::render::RenderFormat;
use crate::render::{
    CompanyHeader, DocumentRender, DocumentView, InvoiceLineView, InvoiceRender, InvoiceView,
    Medium, RenderJob, RenderedDoc, SinkDevice, SinkJob, ThermalReceiptRender, ThermalReceiptView,
};
use sl_contract::dto::{
    CompanyProfile, DocType, DocumentTemplate, DocumentTemplateCreateRequest,
    DocumentTemplateIdRequest, DocumentTemplateUpdateRequest, DocumentTemplatesResponse,
    DocumentTextResponse, Empty, PrintDocumentRequest, PrintDocumentResponse, PrintLogListRequest,
    PrintLogListResponse, PrintPreviewRequest, PrintPreviewResponse, PrintSource, PrinterKind,
    PrinterProfile,
};
use sl_contract::permissions::{
    CHEQUES_MANAGE, ITEMS_VIEW_COST, PAYABLES_PAYMENT, RECEIVABLES_RECEIPT, SALES_REPRINT,
    SETTINGS_EDIT, SETTINGS_VIEW, STOCK_VIEW,
};
use std::cell::RefCell;

/// Most copies of one document in one print.
pub(crate) const MAX_COPIES: i64 = 10;

/// The company identity printed on every document (F19-FR-004).
pub(crate) fn company_header(profile: &CompanyProfile) -> CompanyHeader {
    CompanyHeader {
        name: profile.business_name.clone(),
        address1: profile.address1.clone(),
        address2: profile.address2.clone(),
        address3: profile.address3.clone(),
        phone1: profile.phone1.clone(),
        phone2: profile.phone2.clone(),
        tagline: profile.tagline.clone(),
        footer: profile.document_footer.clone(),
    }
}

/// Template options, read from the stored `source` (F19-FR-007). Missing values take
/// the layout defaults.
#[derive(Debug, Clone, Default)]
pub(crate) struct Options {
    columns: Option<i64>,
    lines_per_page: Option<i64>,
    footer: Option<String>,
    show: serde_json::Map<String, serde_json::Value>,
}

const TOP_KEYS: [&str; 4] = ["columns", "lines_per_page", "footer", "show"];
const SHOW_KEYS: [&str; 5] = [
    "customer_address",
    "cashier",
    "make",
    "signature_lines",
    "page_numbers",
];
const MAX_FOOTER: usize = 200;

impl Options {
    pub(crate) fn parse(source: &serde_json::Value) -> Self {
        Self {
            columns: source.get("columns").and_then(serde_json::Value::as_i64),
            lines_per_page: source
                .get("lines_per_page")
                .and_then(serde_json::Value::as_i64),
            footer: source
                .get("footer")
                .and_then(serde_json::Value::as_str)
                .filter(|f| !f.trim().is_empty())
                .map(str::to_string),
            show: source
                .get("show")
                .and_then(serde_json::Value::as_object)
                .cloned()
                .unwrap_or_default(),
        }
    }

    /// A show flag: `true`/`false` as stored, else the default.
    fn flag(&self, name: &str, default: bool) -> bool {
        self.show
            .get(name)
            .and_then(serde_json::Value::as_bool)
            .unwrap_or(default)
    }

    fn columns_or(&self, default: i64) -> u16 {
        u16::try_from(self.columns.unwrap_or(default)).unwrap_or(100)
    }

    fn lines_or(&self, default: i64) -> u16 {
        u16::try_from(self.lines_per_page.unwrap_or(default)).unwrap_or(30)
    }
}

/// The column counts a template may use on each printer kind (F19-FR-004/005).
fn allowed_columns(kind: PrinterKind) -> Option<&'static [i64]> {
    match kind {
        PrinterKind::DotMatrix => Some(&[80, 100, 136]),
        PrinterKind::Thermal => Some(&[42, 48]),
        PrinterKind::A4 | PrinterKind::A5 | PrinterKind::Pdf => None,
    }
}

/// Validate a template source for a printer kind (F19-FR-007). Returns the source
/// as stored: only the known keys, with the values checked.
pub(crate) fn validate_source(
    kind: PrinterKind,
    source: &serde_json::Value,
) -> AppResult<serde_json::Value> {
    let obj = source.as_object().ok_or_else(|| {
        AppError::invalid(
            "source",
            "INVALID_SOURCE",
            "The template source must be an object",
        )
    })?;
    if let Some(key) = obj.keys().find(|k| !TOP_KEYS.contains(&k.as_str())) {
        return Err(AppError::invalid(
            "source",
            "UNKNOWN_KEY",
            format!("`{key}` is not a template option"),
        ));
    }
    if let Some(v) = obj.get("columns") {
        let c = v.as_i64().ok_or_else(|| {
            AppError::invalid(
                "columns",
                "INVALID_LAYOUT",
                "Columns must be a whole number",
            )
        })?;
        let ok = match allowed_columns(kind) {
            Some(list) => list.contains(&c),
            None => (60..=160).contains(&c),
        };
        if !ok {
            return Err(AppError::invalid(
                "columns",
                "INVALID_LAYOUT",
                format!("Columns {c} is not allowed for this printer"),
            ));
        }
    }
    if let Some(v) = obj.get("lines_per_page")
        && !v.as_i64().is_some_and(|n| (10..=80).contains(&n))
    {
        return Err(AppError::invalid(
            "lines_per_page",
            "INVALID_LAYOUT",
            "Lines per page must be between 10 and 80",
        ));
    }
    if let Some(v) = obj.get("footer") {
        let f = v.as_str().ok_or_else(|| {
            AppError::invalid("footer", "INVALID_LAYOUT", "The footer must be text")
        })?;
        if f.chars().count() > MAX_FOOTER || f.chars().any(char::is_control) {
            return Err(AppError::invalid(
                "footer",
                "INVALID_LAYOUT",
                format!("The footer is at most {MAX_FOOTER} plain characters"),
            ));
        }
    }
    if let Some(v) = obj.get("show") {
        let show = v.as_object().ok_or_else(|| {
            AppError::invalid(
                "show",
                "INVALID_LAYOUT",
                "`show` must be an object of flags",
            )
        })?;
        for (key, flag) in show {
            if !SHOW_KEYS.contains(&key.as_str()) {
                return Err(AppError::invalid(
                    "show",
                    "UNKNOWN_KEY",
                    format!("`{key}` cannot be shown or hidden"),
                ));
            }
            if !flag.is_boolean() {
                return Err(AppError::invalid(
                    "show",
                    "INVALID_LAYOUT",
                    format!("`{key}` must be true or false"),
                ));
            }
        }
    }
    Ok(source.clone())
}

/// The medium a printer kind lays documents out for (F19-FR-001). A PDF
/// profile lays out as A4 and saves the PDF file (F19-FR-001 PDF).
pub(crate) fn medium_of(kind: PrinterKind) -> AppResult<Medium> {
    match kind {
        PrinterKind::DotMatrix => Ok(Medium::DotMatrix),
        PrinterKind::Thermal => Ok(Medium::Thermal),
        PrinterKind::A4 | PrinterKind::Pdf => Ok(Medium::A4),
        PrinterKind::A5 => Ok(Medium::A5),
    }
}

/// The template kind a printer kind uses: a PDF profile uses the A4 templates.
pub(crate) fn template_kind(kind: PrinterKind) -> PrinterKind {
    match kind {
        PrinterKind::Pdf => PrinterKind::A4,
        other => other,
    }
}

/// Template columns and lines when the template does not set them.
pub(crate) fn defaults_for(kind: PrinterKind) -> (i64, i64) {
    match kind {
        PrinterKind::DotMatrix => (100, 30),
        PrinterKind::Thermal => (48, 30),
        PrinterKind::A4 | PrinterKind::Pdf => (100, 40),
        PrinterKind::A5 => (80, 26),
    }
}

/// The sink's view of a printer profile (F19-FR-001, F02-FR-004).
pub(crate) fn device_of(p: &PrinterProfile) -> SinkDevice {
    SinkDevice {
        printer_profile_id: p.id,
        kind: p.kind,
        os_printer_name: p.os_printer_name.clone(),
        drawer_kick: p.drawer_kick,
    }
}

/// The sink device for an optional printer id, read inside a transaction.
pub(crate) fn sink_device(tx: &dyn Tx, profile_id: Option<i64>) -> AppResult<Option<SinkDevice>> {
    let Some(id) = profile_id else {
        return Ok(None);
    };
    let profile = tx
        .printers()
        .profile(id)?
        .ok_or_else(|| AppError::not_found("Printer not found"))?;
    Ok(Some(device_of(&profile)))
}

/// The text the built-in templates print in the header of a copy.
fn copy_view(loaded: &Loaded, copy_no: i64) -> DocumentView {
    let mut view = loaded.view.clone();
    view.copy_no = copy_no;
    view
}

/// Build the render job for one copy of a document on a template.
pub(crate) fn job_for(
    loaded: &Loaded,
    copy_no: i64,
    kind: PrinterKind,
    opts: &Options,
    base: &CompanyHeader,
    drawer_kick: bool,
) -> AppResult<RenderJob> {
    let mut header = base.clone();
    if let Some(footer) = &opts.footer {
        header.footer = footer.clone();
    }
    let (default_cols, default_lines) = defaults_for(kind);
    let medium = medium_of(kind)?;
    let show_address = opts.flag("customer_address", true);
    let show_cashier = opts.flag("cashier", true);
    let show_make = opts.flag("make", true);

    if loaded.doc == DocType::Invoice
        && kind == PrinterKind::DotMatrix
        && let Some(inv) = &loaded.invoice
    {
        {
            let mut inv = inv.clone();
            inv.copy_no = copy_no;
            inv.reprint = copy_no > 1;
            if !show_address {
                inv.customer_address.clear();
            }
            if !show_cashier {
                inv.cashier.clear();
            }
            if !show_make {
                for l in &mut inv.lines {
                    l.make = None;
                }
            }
            return Ok(RenderJob::Invoice(InvoiceRender {
                header,
                invoice: inv,
                columns: opts.columns_or(default_cols),
                body_lines_per_page: opts.lines_or(default_lines),
            }));
        }
    }
    if loaded.doc == DocType::Invoice
        && kind == PrinterKind::Thermal
        && let Some(rec) = &loaded.receipt
    {
        {
            let mut rec = rec.clone();
            rec.copy_no = copy_no;
            if !show_cashier {
                rec.cashier.clear();
            }
            // F19-FR-011: a cash sale opens the drawer (only on the first print).
            let cash_sale = rec.payments.iter().any(|(method, _)| method == "CASH");
            return Ok(RenderJob::ThermalReceipt(ThermalReceiptRender {
                header,
                receipt: rec,
                width_chars: opts.columns_or(default_cols),
                drawer_kick: drawer_kick && cash_sale,
            }));
        }
    }

    let mut view = copy_view(loaded, copy_no);
    view.meta.retain(|(label, _)| match label.as_str() {
        "Address" => show_address,
        "Cashier" => show_cashier,
        _ => true,
    });
    Ok(RenderJob::Document(DocumentRender {
        header,
        document: view,
        medium,
        width: opts.columns_or(default_cols),
        lines_per_page: opts.lines_or(default_lines),
        page_numbers: opts.flag("page_numbers", false),
        signature_lines: opts.flag("signature_lines", false),
    }))
}

fn invalid_copies() -> AppError {
    AppError::invalid(
        "copies",
        "OUT_OF_RANGE",
        format!("Print between 1 and {MAX_COPIES} copies"),
    )
}

/// What a print run decided, and what it produced.
pub(crate) struct PrintResult {
    pub content: String,
    pub format: RenderFormat,
    pub pages: i64,
    pub template_id: Option<i64>,
    pub copy_no: i64,
    pub is_reprint: bool,
    /// `None` for a preview (nothing was delivered or logged).
    pub response: Option<PrintDocumentResponse>,
}

/// One print request, as the pipeline needs it.
pub(crate) struct PrintInput {
    pub doc: DocType,
    pub doc_id: i64,
    pub profile_id: Option<i64>,
    pub copies: Option<i64>,
    pub template_id: Option<i64>,
    /// The printer kind a preview lays out for (no printer is needed).
    pub preview_kind: Option<PrinterKind>,
}

/// Whether a run delivers and counts (print) or only renders (preview).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Deliver,
    Preview,
}

/// A delivery that failed, kept to log after the transaction rolls back.
pub(crate) struct FailedPrint {
    pub doc: DocType,
    pub doc_id: i64,
    pub template: Option<(i64, i64)>,
    pub profile_id: Option<i64>,
    pub copy_no: i64,
    pub is_reprint: bool,
    pub message: String,
}

/// The printer a run uses: the requested one, the user's or the shop's default, or
/// none (output goes to the print folder as a dot-matrix job).
fn printer_for(
    tx: &dyn Tx,
    user_id: i64,
    doc: DocType,
    requested: Option<i64>,
) -> AppResult<(Option<PrinterProfile>, Option<i64>)> {
    if let Some(id) = requested {
        let profile = tx
            .printers()
            .profile(id)?
            .ok_or_else(|| AppError::not_found("Printer not found"))?;
        if !profile.is_active {
            return Err(AppError::conflict("This printer is not active"));
        }
        return Ok((Some(profile), None));
    }
    let map = match tx.printers().map_entry(doc.as_str(), Some(user_id))? {
        Some(m) => Some(m),
        None => tx.printers().map_entry(doc.as_str(), None)?,
    };
    match map {
        Some(m) => {
            let profile = tx
                .printers()
                .profile(m.printer_profile_id)?
                .filter(|p| p.is_active);
            Ok((profile, Some(m.copies)))
        }
        None => Ok((None, None)),
    }
}

impl App {
    /// The template a run uses: the one asked for (it must match the document and
    /// the printer kind) or the default for the document type and printer kind.
    fn template_for(
        &self,
        tx: &dyn Tx,
        doc: DocType,
        printer: PrinterKind,
        requested: Option<i64>,
    ) -> AppResult<DocumentTemplate> {
        let kind = template_kind(printer);
        match requested {
            Some(id) => {
                let t = tx
                    .document_templates()
                    .get(id)?
                    .ok_or_else(|| AppError::not_found("Template not found"))?;
                if t.doc_type != doc || t.printer_kind != kind {
                    return Err(AppError::invalid(
                        "template_id",
                        "MISMATCH",
                        "That template is for another document or printer",
                    ));
                }
                Ok(t)
            }
            None => tx
                .document_templates()
                .default_for(doc.as_str(), kind.as_str())?
                .ok_or_else(|| {
                    AppError::invalid(
                        "template_id",
                        "NO_TEMPLATE",
                        "There is no template for this document on this printer",
                    )
                }),
        }
    }

    /// The whole print run for one document, inside the caller's transaction.
    pub(crate) fn run_print(
        &self,
        tx: &dyn Tx,
        ctx: &Ctx,
        actor: &Actor,
        input: &PrintInput,
        mode: Mode,
        failed: &RefCell<Option<FailedPrint>>,
    ) -> AppResult<PrintResult> {
        let at = &self.now_iso();
        let today = self.clock.now().colombo_date();
        let show_cost = actor.allows(ITEMS_VIEW_COST);
        let company = tx.company().get()?.unwrap_or_default();
        let base = company_header(&company);
        let loaded = documents::load(tx, input.doc, input.doc_id, show_cost, today)?;
        if loaded.state == DocState::Draft && !documents::previews_drafts(input.doc) {
            return Err(AppError::conflict(format!(
                "Only a posted {} can be printed",
                doc_noun(input.doc)
            )));
        }

        // Printer and template. A preview needs no printer unless one is named.
        let (profile, map_copies) = match mode {
            Mode::Deliver => printer_for(tx, actor.user_id, input.doc, input.profile_id)?,
            Mode::Preview => match input.profile_id {
                Some(_) => printer_for(tx, actor.user_id, input.doc, input.profile_id)?,
                None => (None, None),
            },
        };
        let kind = input
            .preview_kind
            .or(profile.as_ref().map(|p| p.kind))
            .unwrap_or(PrinterKind::DotMatrix);
        medium_of(kind)?;
        let device = profile.as_ref().map(device_of);
        let template = self.template_for(tx, input.doc, kind, input.template_id)?;
        let opts = Options::parse(&template.source);

        // Copies: a counted print of a posted document; the first print of an invoice
        // follows the sales settings, other first prints the printer map; a reprint is
        // one copy (F19-FR-008, F19-AC-004).
        let counted = loaded.state == DocState::Counted;
        let base_count = loaded.printed_count;
        let copies = if mode == Mode::Preview || !counted {
            1
        } else {
            match input.copies {
                Some(c) if (1..=MAX_COPIES).contains(&c) => c,
                Some(_) => return Err(invalid_copies()),
                None if base_count > 0 => 1,
                None if input.doc == DocType::Invoice => {
                    let cfg = crate::sales::sales_settings(tx)?;
                    if loaded.credit {
                        cfg.copies_credit
                    } else {
                        cfg.copies_cash
                    }
                }
                None => map_copies.unwrap_or(1),
            }
        };
        let first_copy = if counted {
            base_count + 1
        } else {
            base_count.max(1)
        };
        let is_reprint = base_count > 0;

        let mut content = String::new();
        let mut payloads: Vec<Vec<u8>> = Vec::new();
        let mut pages: i64 = 0;
        let mut format = RenderFormat::Text;
        for k in 0..copies {
            let copy_no = first_copy + k;
            // The drawer opens once per cash sale, never on a reprint (F19-FR-011).
            let drawer = mode == Mode::Deliver
                && !is_reprint
                && k == 0
                && profile.as_ref().is_some_and(|p| p.drawer_kick);
            let job = job_for(&loaded, copy_no, kind, &opts, &base, drawer)?;
            let rendered: RenderedDoc = self.renderer.render(&job)?;
            content.push_str(&rendered.content);
            format = rendered.format;
            pages += i64::from(rendered.pages);
            payloads.extend(rendered.payloads);
        }
        let last_copy = first_copy + copies - 1;
        let template_ref = Some((template.id, template.version));

        if mode == Mode::Preview || loaded.state == DocState::Draft {
            return Ok(PrintResult {
                content,
                format,
                pages,
                template_id: Some(template.id),
                copy_no: last_copy,
                is_reprint,
                response: None,
            });
        }

        // Delivery is the last step. Logs are written first so the output name can
        // carry the first log id; a failed delivery rolls all of this back.
        let mut first_log: Option<i64> = None;
        for copy_no in first_copy..=last_copy {
            let id = tx.print_log().insert(&NewPrintLog {
                doc_type: input.doc.as_str(),
                doc_id: Some(input.doc_id),
                template_id: Some(template.id),
                template_version: Some(template.version),
                printer_profile_id: profile.as_ref().map(|p| p.id),
                user_id: actor.user_id,
                copy_no,
                is_reprint: copy_no > 1 || is_reprint,
                at,
                status: "OK",
                error: None,
            })?;
            first_log.get_or_insert(id);
        }
        let name = format!(
            "{}-{}-print-{}",
            input.doc.as_str().to_lowercase().replace('_', "-"),
            input.doc_id,
            first_log.unwrap_or(0)
        );
        let destination = match self.print_sink.deliver(&SinkJob {
            name: &name,
            format,
            payloads: &payloads,
            device: device.as_ref(),
        }) {
            Ok(d) => d,
            Err(e) => {
                *failed.borrow_mut() = Some(FailedPrint {
                    doc: input.doc,
                    doc_id: input.doc_id,
                    template: template_ref,
                    profile_id: profile.as_ref().map(|p| p.id),
                    copy_no: first_copy,
                    is_reprint,
                    message: e.message.clone(),
                });
                return Err(e);
            }
        };

        let printed_count = if counted {
            let new_count = base_count + copies;
            documents::set_printed_count(tx, input.doc, input.doc_id, new_count)?;
            new_count
        } else {
            base_count
        };
        if is_reprint && counted {
            let mut rec =
                self.audit_record(ctx, actor.user_id, "print.reprinted", input.doc.as_str());
            rec.entity_id = Some(input.doc_id);
            rec.summary = Some(format!(
                "Copy {last_copy} of {} printed",
                input.doc.as_str()
            ));
            tx.audit().insert(&rec)?;
        }
        let response = PrintDocumentResponse {
            doc_type: input.doc,
            doc_id: input.doc_id,
            template_id: template.id,
            template_version: template.version,
            printer_profile_id: profile.as_ref().map(|p| p.id),
            copy_nos: if counted {
                (first_copy..=last_copy).collect()
            } else {
                vec![first_copy]
            },
            pages,
            destination,
            printed_count,
            is_reprint,
        };
        Ok(PrintResult {
            content,
            format,
            pages,
            template_id: Some(template.id),
            copy_no: last_copy,
            is_reprint,
            response: Some(response),
        })
    }

    /// Record a failed delivery (F19-FR-009). Best effort: the caller already has the
    /// real error.
    pub(crate) fn log_failed_print(&self, user_id: i64, failed: &FailedPrint) {
        let at = self.now_iso();
        let _ = self.write(|tx| {
            tx.print_log()
                .insert(&NewPrintLog {
                    doc_type: failed.doc.as_str(),
                    doc_id: Some(failed.doc_id),
                    template_id: failed.template.map(|t| t.0),
                    template_version: failed.template.map(|t| t.1),
                    printer_profile_id: failed.profile_id,
                    user_id,
                    copy_no: failed.copy_no,
                    is_reprint: failed.is_reprint,
                    at: &at,
                    status: "FAILED",
                    error: Some(&failed.message),
                })
                .map(|_| ())
        });
    }

    /// F19-FR-001..010: print a posted document. Idempotent on `client_request_id`.
    pub fn print_document(
        &self,
        ctx: &Ctx,
        req: PrintDocumentRequest,
    ) -> AppResult<PrintDocumentResponse> {
        let actor = self.authorize_any(ctx, documents::print_permissions(req.doc_type))?;
        let at = self.now_iso();
        let failed = RefCell::new(None);
        let input = PrintInput {
            doc: req.doc_type,
            doc_id: req.doc_id,
            profile_id: req.printer_profile_id,
            copies: req.copies,
            template_id: req.template_id,
            preview_kind: None,
        };
        let result = self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "print_document",
                actor.user_id,
                &at,
                || {
                    let out = self.run_print(tx, ctx, &actor, &input, Mode::Deliver, &failed)?;
                    out.response.ok_or_else(|| {
                        AppError::invalid("doc_id", "DRAFT", "A draft is not sent to a printer")
                    })
                },
            )
        });
        if let Some(f) = failed.into_inner() {
            self.log_failed_print(actor.user_id, &f);
        }
        result
    }

    /// The per-document text print commands (F06, F07, F10, F11, F12, F13): the same
    /// pipeline as `print_document` with the default printer, template and copies.
    /// Returns the readable text for the screen and the last copy number.
    pub(crate) fn document_text_print(
        &self,
        ctx: &Ctx,
        doc: DocType,
        doc_id: i64,
    ) -> AppResult<DocumentTextResponse> {
        let actor = self.authorize_any(ctx, documents::print_permissions(doc))?;
        let failed = RefCell::new(None);
        let input = PrintInput {
            doc,
            doc_id,
            profile_id: None,
            copies: None,
            template_id: None,
            preview_kind: None,
        };
        let result =
            self.write(|tx| self.run_print(tx, ctx, &actor, &input, Mode::Deliver, &failed));
        if let Some(f) = failed.into_inner() {
            self.log_failed_print(actor.user_id, &f);
        }
        let out = result?;
        Ok(DocumentTextResponse {
            content: out.content,
            copy_no: out.copy_no,
        })
    }

    /// F19 §7: preview a document or a sample against a template. Nothing is
    /// delivered, counted or logged.
    pub fn print_preview(
        &self,
        ctx: &Ctx,
        req: PrintPreviewRequest,
    ) -> AppResult<PrintPreviewResponse> {
        let printer_kind = req.printer_kind.unwrap_or(PrinterKind::DotMatrix);
        match req.source {
            PrintSource::Document => {
                let doc_id = req.doc_id.ok_or_else(|| {
                    AppError::invalid("doc_id", "REQUIRED", "Choose a document to preview")
                })?;
                let actor = self.authorize_any(ctx, documents::print_permissions(req.doc_type))?;
                let input = PrintInput {
                    doc: req.doc_type,
                    doc_id,
                    profile_id: None,
                    copies: None,
                    template_id: req.template_id,
                    preview_kind: Some(printer_kind),
                };
                let failed = RefCell::new(None);
                let out = self
                    .write(|tx| self.run_print(tx, ctx, &actor, &input, Mode::Preview, &failed))?;
                Ok(PrintPreviewResponse {
                    doc_type: req.doc_type,
                    template_id: out.template_id,
                    format: contract_format(out.format),
                    content: out.content,
                    pages: out.pages,
                    is_reprint: out.is_reprint,
                    copy_no: out.copy_no,
                })
            }
            PrintSource::Sample => {
                self.authorize(ctx, None)?;
                let company = self.read(|tx| tx.company().get())?.unwrap_or_default();
                let header = company_header(&company);
                let (template, opts) = self.read(|tx| {
                    let t = self.template_for(tx, req.doc_type, printer_kind, req.template_id)?;
                    let o = Options::parse(&t.source);
                    Ok((t, o))
                })?;
                let loaded = documents::sample_loaded_for(req.doc_type);
                let job = job_for(&loaded, 1, printer_kind, &opts, &header, false)?;
                let doc = self.renderer.render(&job)?;
                Ok(PrintPreviewResponse {
                    doc_type: req.doc_type,
                    template_id: Some(template.id),
                    format: contract_format(doc.format),
                    content: doc.content,
                    pages: i64::from(doc.pages),
                    is_reprint: false,
                    copy_no: 1,
                })
            }
        }
    }

    /// F19 §7: the print log, newest first. Anyone who can print a document type
    /// (or reads settings) sees its log.
    pub fn print_log_list(
        &self,
        ctx: &Ctx,
        req: PrintLogListRequest,
    ) -> AppResult<PrintLogListResponse> {
        self.authorize_any(
            ctx,
            &[
                SALES_REPRINT,
                RECEIVABLES_RECEIPT,
                PAYABLES_PAYMENT,
                CHEQUES_MANAGE,
                STOCK_VIEW,
                SETTINGS_VIEW,
            ],
        )?;
        let limit = req.limit.unwrap_or(100).clamp(1, 500);
        let entries = self.read(|tx| {
            tx.print_log()
                .list(req.doc_type.map(|d| d.as_str()), req.doc_id, limit)
        })?;
        Ok(PrintLogListResponse { entries })
    }

    /// F19-FR-003/007: every template, all versions, in catalogue order.
    pub fn document_templates_list(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<DocumentTemplatesResponse> {
        self.authorize(ctx, None)?;
        let templates = self.read(|tx| tx.document_templates().list())?;
        Ok(DocumentTemplatesResponse { templates })
    }

    pub fn document_templates_get(
        &self,
        ctx: &Ctx,
        req: DocumentTemplateIdRequest,
    ) -> AppResult<DocumentTemplate> {
        self.authorize(ctx, None)?;
        self.read(|tx| tx.document_templates().get(req.id))?
            .ok_or_else(|| AppError::not_found("Template not found"))
    }

    /// F19-FR-007 (Owner): a new template family, version 1.
    pub fn document_templates_create(
        &self,
        ctx: &Ctx,
        req: DocumentTemplateCreateRequest,
    ) -> AppResult<DocumentTemplate> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        let name = clean_name(&req.name)?;
        let source = validate_source(req.printer_kind, &req.source)?;
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "document_templates_create",
                actor.user_id,
                &at,
                || {
                    if tx
                        .document_templates()
                        .latest_of(req.doc_type.as_str(), req.printer_kind.as_str(), &name)?
                        .is_some()
                    {
                        return Err(AppError::conflict(
                            "A template with this name already exists",
                        ));
                    }
                    let source_json = source.to_string();
                    let id = tx.document_templates().insert(&NewDocumentTemplate {
                        doc_type: req.doc_type.as_str(),
                        printer_kind: req.printer_kind.as_str(),
                        name: &name,
                        version: 1,
                        source_json: &source_json,
                        is_builtin: false,
                        is_default: false,
                        at: &at,
                        by: actor.user_id,
                    })?;
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "document_template.created",
                        "document_template",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(name.clone());
                    tx.audit().insert(&rec)?;
                    tx.document_templates()
                        .get(id)?
                        .ok_or_else(|| AppError::internal("template vanished"))
                },
            )
        })
    }

    /// F19-FR-007 (Owner): an edit creates the next version of the template family.
    /// `is_default` moves the default for the document type and printer kind to it.
    pub fn document_templates_update(
        &self,
        ctx: &Ctx,
        req: DocumentTemplateUpdateRequest,
    ) -> AppResult<DocumentTemplate> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx
                .document_templates()
                .get(req.id)?
                .ok_or_else(|| AppError::not_found("Template not found"))?;
            let name = match &req.name {
                Some(n) => clean_name(n)?,
                None => before.name.clone(),
            };
            let source = match &req.source {
                Some(s) => validate_source(before.printer_kind, s)?,
                None => before.source.clone(),
            };
            let make_default = req.is_default.unwrap_or(before.is_default);
            if before.is_default && !make_default {
                return Err(AppError::invalid(
                    "is_default",
                    "REQUIRED",
                    "Choose another template as the default instead",
                ));
            }
            let next_version = tx
                .document_templates()
                .latest_of(
                    before.doc_type.as_str(),
                    before.printer_kind.as_str(),
                    &name,
                )?
                .map_or(1, |t| t.version + 1);
            if make_default {
                tx.document_templates()
                    .clear_defaults(before.doc_type.as_str(), before.printer_kind.as_str())?;
            }
            let source_json = source.to_string();
            let id = tx.document_templates().insert(&NewDocumentTemplate {
                doc_type: before.doc_type.as_str(),
                printer_kind: before.printer_kind.as_str(),
                name: &name,
                version: next_version,
                source_json: &source_json,
                is_builtin: before.is_builtin,
                is_default: make_default,
                at: &at,
                by: actor.user_id,
            })?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "document_template.updated",
                "document_template",
            );
            rec.entity_id = Some(id);
            rec.summary = Some(format!("Version {next_version} of {name}"));
            rec.entity_code = Some(name);
            tx.audit().insert(&rec)?;
            tx.document_templates()
                .get(id)?
                .ok_or_else(|| AppError::internal("template vanished"))
        })
    }
}

fn clean_name(raw: &str) -> AppResult<String> {
    let name = raw.trim();
    if name.is_empty() || name.chars().count() > 60 || name.chars().any(char::is_control) {
        return Err(AppError::invalid(
            "name",
            "INVALID_NAME",
            "A template name is 1 to 60 characters",
        ));
    }
    Ok(name.to_string())
}

/// `a document` / `an invoice` wording for messages.
fn doc_noun(doc: DocType) -> &'static str {
    match doc {
        DocType::Invoice => "invoice",
        DocType::Receipt => "receipt",
        DocType::SalesReturn => "sales return",
        DocType::Grn => "GRN",
        DocType::PurchaseReturn => "purchase return",
        DocType::SupplierPayment => "payment voucher",
        DocType::CommissionPayment => "commission payment voucher",
        DocType::BankDeposit => "bank deposit",
        DocType::Quotation => "quotation",
        DocType::InsuranceBill => "insurance claim bill",
        DocType::GlVoucher => "voucher",
        DocType::GlJournal => "journal entry",
    }
}

fn contract_format(f: RenderFormat) -> sl_contract::print::RenderFormat {
    match f {
        RenderFormat::Text => sl_contract::print::RenderFormat::Text,
        RenderFormat::Svg => sl_contract::print::RenderFormat::Svg,
        RenderFormat::Pdf => sl_contract::print::RenderFormat::Pdf,
    }
}

/// Sample invoice used by previews without a document (backend plan §4.6).
pub(crate) fn sample_invoice() -> InvoiceView {
    let lines = vec![
        sample_line(
            "MBRK CT100 01",
            "Brake shoe set rear",
            Some("Bajaj CT100"),
            1,
            89500,
        ),
        sample_line(
            "TPST RE205 02",
            "Timing piston set",
            Some("Bajaj RE 205"),
            2,
            3850000,
        ),
        sample_line(
            "MOIL 4T2050 01",
            "Engine oil 4T 20W-50 1L",
            Some("Universal"),
            1,
            145000,
        ),
    ];
    let gross = lines.iter().map(|l| l.amount).sum();
    InvoiceView {
        number: "INV-000001".to_string(),
        title: "INVOICE".to_string(),
        customer_name: "Walk-in customer".to_string(),
        customer_address: String::new(),
        cashier: "CASH1".to_string(),
        date: "15-12-2026".to_string(),
        time: "10:30".to_string(),
        lines,
        gross,
        discount: 0,
        net_total: gross,
        copy_no: 1,
        tax: None,
        reprint: false,
    }
}

fn sample_line(
    code: &str,
    description: &str,
    make: Option<&str>,
    units: i64,
    price: i64,
) -> InvoiceLineView {
    InvoiceLineView {
        code: code.to_string(),
        description: description.to_string(),
        make: make.map(str::to_string),
        qty: units * 1000,
        unit_price: price,
        amount: units * price,
    }
}

pub(crate) fn sample_receipt(invoice: &InvoiceView) -> ThermalReceiptView {
    ThermalReceiptView {
        number: invoice.number.clone(),
        customer_name: invoice.customer_name.clone(),
        cashier: invoice.cashier.clone(),
        date: invoice.date.clone(),
        time: invoice.time.clone(),
        lines: invoice.lines.clone(),
        gross: invoice.gross,
        discount: invoice.discount,
        net_total: invoice.net_total,
        payments: vec![("CASH".to_string(), invoice.net_total)],
        change: 0,
        copy_no: 1,
        tax: None,
    }
}
