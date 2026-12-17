//! F02-FR-004 printer profiles and the document → printer map (read side;
//! editing arrives with the print slice).

use crate::app::App;
use crate::app::idempotent;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::NewPrinterProfile;
use crate::print::{MAX_COPIES, company_header, defaults_for, device_of, medium_of};
use crate::render::{DocColumn, DocumentRender, DocumentView, RenderJob, SinkJob};
use sl_contract::dto::{
    DocumentPrinterMapResponse, DocumentPrinterMapSetRequest, Empty, PrinterKind,
    PrinterOsListResponse, PrinterProfile, PrinterProfileSaveRequest, PrinterProfilesListResponse,
    PrinterTestRequest, PrinterTestResponse,
};

impl App {
    pub fn printer_profiles_list(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<PrinterProfilesListResponse> {
        self.authorize(ctx, None)?;
        self.read(|tx| {
            Ok(PrinterProfilesListResponse {
                profiles: tx.printers().profiles()?,
            })
        })
    }

    pub fn document_printer_map_get(
        &self,
        ctx: &Ctx,
        _req: Empty,
    ) -> AppResult<DocumentPrinterMapResponse> {
        self.authorize(ctx, None)?;
        self.read(|tx| {
            Ok(DocumentPrinterMapResponse {
                entries: tx.printers().document_map()?,
            })
        })
    }
}

use sl_contract::permissions::{SETTINGS_EDIT, SETTINGS_VIEW};

/// Printer discovery is not built yet (spike S2): say so, and say what to do.
const OS_NOTE: &str = "Discovering printers from the operating system is not available in this build. Type the printer's name in the printer profile instead.";

/// Columns a profile may use on its printer kind (the table CHECK, F02-FR-004).
fn profile_columns(kind: PrinterKind, columns: Option<i64>) -> AppResult<Option<i64>> {
    let Some(c) = columns else { return Ok(None) };
    let ok = match kind {
        PrinterKind::DotMatrix => [80, 100, 136].contains(&c),
        PrinterKind::Thermal => [42, 48].contains(&c),
        PrinterKind::A4 | PrinterKind::A5 | PrinterKind::Pdf => false,
    };
    if ok {
        Ok(Some(c))
    } else {
        Err(AppError::invalid(
            "columns",
            "INVALID_LAYOUT",
            "Columns do not fit this printer kind",
        ))
    }
}

impl App {
    /// F02-FR-004: create or update a printer profile (Owner).
    pub fn printer_profile_save(
        &self,
        ctx: &Ctx,
        req: PrinterProfileSaveRequest,
    ) -> AppResult<PrinterProfile> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let at = self.now_iso();
        let name = req.name.trim().to_string();
        if name.is_empty() || name.chars().count() > 60 {
            return Err(AppError::invalid(
                "name",
                "REQUIRED",
                "A printer name is 1 to 60 characters",
            ));
        }
        let columns = profile_columns(req.kind, req.columns)?;
        if let Some(lines) = req.lines_per_page
            && !(10..=200).contains(&lines)
        {
            return Err(AppError::invalid(
                "lines_per_page",
                "OUT_OF_RANGE",
                "Lines per page must be between 10 and 200",
            ));
        }
        let os_name = req
            .os_printer_name
            .as_deref()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_string);
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "printer_profile_save",
                actor.user_id,
                &at,
                || {
                    if tx
                        .printers()
                        .profiles()?
                        .iter()
                        .any(|p| p.name == name && Some(p.id) != req.id)
                    {
                        return Err(AppError::conflict(
                            "A printer with this name already exists",
                        ));
                    }
                    let np = NewPrinterProfile {
                        name: &name,
                        kind: req.kind.as_str(),
                        os_printer_name: os_name.as_deref(),
                        columns,
                        lines_per_page: req.lines_per_page,
                        condensed: req.condensed,
                        cut_paper: req.cut_paper,
                        drawer_kick: req.drawer_kick,
                        is_active: req.is_active,
                        at: &at,
                        by: actor.user_id,
                    };
                    let id = match req.id {
                        Some(id) => {
                            tx.printers()
                                .profile(id)?
                                .ok_or_else(|| AppError::not_found("Printer not found"))?;
                            tx.printers().update_profile(id, &np)?;
                            id
                        }
                        None => tx.printers().insert_profile(&np)?,
                    };
                    let mut rec = self.audit_record(
                        ctx,
                        actor.user_id,
                        "printer_profile.saved",
                        "printer_profile",
                    );
                    rec.entity_id = Some(id);
                    rec.entity_code = Some(name.clone());
                    tx.audit().insert(&rec)?;
                    tx.printers()
                        .profile(id)?
                        .ok_or_else(|| AppError::internal("printer vanished"))
                },
            )
        })
    }

    /// F02-FR-004: the printer for a document type, shop-wide or for one user.
    /// Without a printer the mapping is removed.
    pub fn document_printer_map_set(
        &self,
        ctx: &Ctx,
        req: DocumentPrinterMapSetRequest,
    ) -> AppResult<DocumentPrinterMapResponse> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        if !(1..=MAX_COPIES).contains(&req.copies) {
            return Err(AppError::invalid(
                "copies",
                "OUT_OF_RANGE",
                format!("Copies must be between 1 and {MAX_COPIES}"),
            ));
        }
        self.write(|tx| {
            if let Some(uid) = req.user_id {
                tx.users()
                    .get(uid)?
                    .ok_or_else(|| AppError::not_found("User not found"))?;
            }
            if let Some(pid) = req.printer_profile_id {
                let p = tx
                    .printers()
                    .profile(pid)?
                    .ok_or_else(|| AppError::not_found("Printer not found"))?;
                if !p.is_active {
                    return Err(AppError::conflict("This printer is not active"));
                }
            }
            tx.printers().set_map(
                req.doc_type.as_str(),
                req.user_id,
                req.printer_profile_id,
                req.copies,
            )?;
            let mut rec = self.audit_record(
                ctx,
                actor.user_id,
                "printer_map.updated",
                "document_printer_map",
            );
            rec.summary = Some(format!(
                "{} → printer {:?}",
                req.doc_type.as_str(),
                req.printer_profile_id
            ));
            tx.audit().insert(&rec)?;
            Ok(DocumentPrinterMapResponse {
                entries: tx.printers().document_map()?,
            })
        })
    }

    /// F19 §7: printers the operating system reports. Not built yet (spike S2): the
    /// list is empty and the note says so.
    pub fn printers_list_os(&self, ctx: &Ctx, _req: Empty) -> AppResult<PrinterOsListResponse> {
        self.authorize(ctx, Some(SETTINGS_VIEW))?;
        Ok(PrinterOsListResponse {
            supported: false,
            note: OS_NOTE.to_string(),
            printers: Vec::new(),
        })
    }

    /// F19 §7: print a test page on a profile's printer (Owner). Nothing is logged or
    /// counted.
    pub fn printer_test(
        &self,
        ctx: &Ctx,
        req: PrinterTestRequest,
    ) -> AppResult<PrinterTestResponse> {
        self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let profile = self
            .read(|tx| tx.printers().profile(req.printer_profile_id))?
            .ok_or_else(|| AppError::not_found("Printer not found"))?;
        if !profile.is_active {
            return Err(AppError::conflict("This printer is not active"));
        }
        let medium = medium_of(profile.kind)?;
        let (width, lines) = defaults_for(profile.kind);
        let company = self.read(|tx| tx.company().get())?.unwrap_or_default();
        let document = DocumentView {
            title: "PRINTER TEST".to_string(),
            copy_no: 1,
            meta: vec![
                ("Printer".to_string(), profile.name.clone()),
                ("Printed at".to_string(), self.now_iso()),
            ],
            columns: vec![DocColumn {
                header: "TEST LINE".to_string(),
                width: 0,
                right: false,
                flex: true,
            }],
            rows: vec![vec!["If you can read this, the printer works.".to_string()]],
            ..DocumentView::default()
        };
        let job = RenderJob::Document(DocumentRender {
            header: company_header(&company),
            document,
            medium,
            width: u16::try_from(width).unwrap_or(100),
            lines_per_page: u16::try_from(lines).unwrap_or(30),
            page_numbers: false,
            signature_lines: false,
        });
        let doc = self.renderer.render(&job)?;
        let stamp: String = self
            .now_iso()
            .chars()
            .filter(char::is_ascii_digit)
            .collect();
        let name = format!("printer-test-{}-{stamp}", profile.id);
        let device = device_of(&profile);
        let destination = self.print_sink.deliver(&SinkJob {
            name: &name,
            format: doc.format,
            payloads: &doc.payloads,
            device: Some(&device),
        })?;
        Ok(PrinterTestResponse {
            destination,
            pages: i64::from(doc.pages),
        })
    }
}
