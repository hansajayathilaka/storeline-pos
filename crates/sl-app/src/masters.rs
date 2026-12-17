//! F22 master-data package import from the UI (owner only, `masters.import`).
//!
//! `masters_import_preview` parses and validates a package and reports what an import
//! would do; it writes nothing (the import runs and is rolled back). `masters_import_apply`
//! imports the package in one transaction together with its idempotency record and
//! the audit row, so a repeat with the same `client_request_id` returns the stored
//! result. The package format is the seed format (`crate::seed`); the writer is the
//! seed writer, reached through [`crate::ports::MasterImportRepo`].

use crate::app::{App, idempotent};
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use crate::ports::MasterImportRun;
use crate::seed::{self, SeedFile, SeedReport};
use sl_contract::dto::{
    FieldError, MastersImportApplyRequest, MastersImportApplyResponse, MastersImportCount,
    MastersImportPreviewRequest, MastersImportPreviewResponse,
};
use sl_contract::masters::MAX_PACKAGE_BYTES;
use sl_contract::permissions::MASTERS_IMPORT;

/// Shown when the database already holds posted documents or stock movements.
pub const POSTED_DOCUMENTS_MESSAGE: &str = "This database already holds posted documents or stock movements. Master data can only be imported into a database without them.";

/// The file name used when the client sends none.
const DEFAULT_SOURCE_NAME: &str = "masters-package.json";
const MAX_SOURCE_NAME: usize = 120;
/// Ends the preview's write transaction without a commit.
const PREVIEW_ROLLBACK: &str = "master import preview rolled back";

impl App {
    /// Check a package and report what an import would do. Nothing is kept.
    pub fn masters_import_preview(
        &self,
        ctx: &Ctx,
        req: MastersImportPreviewRequest,
    ) -> AppResult<MastersImportPreviewResponse> {
        let actor = self.authorize(ctx, Some(MASTERS_IMPORT))?;
        let file = parse_package(&req.content)?;
        let errors = seed::validate(&file);
        if !errors.is_empty() {
            return Ok(MastersImportPreviewResponse {
                company_name: file.company.name.clone(),
                generated_from: file.generated_from.clone(),
                can_apply: false,
                blocked_reason: None,
                counts: Vec::new(),
                errors,
                issues: Vec::new(),
            });
        }
        if self.read(|tx| tx.master_import().posted_documents_exist())? {
            return Ok(MastersImportPreviewResponse {
                company_name: file.company.name.clone(),
                generated_from: file.generated_from.clone(),
                can_apply: false,
                blocked_reason: Some(POSTED_DOCUMENTS_MESSAGE.to_string()),
                counts: Vec::new(),
                errors: Vec::new(),
                issues: Vec::new(),
            });
        }

        let source = source_name(req.file_name.as_deref());
        let run = MasterImportRun {
            source_name: &source,
            actor_user_id: actor.user_id,
            client: ctx.client.as_deref(),
            app_version: &self.app_version,
        };
        // The import runs for real inside a write transaction, which is then rolled
        // back: the counts are exactly what an import would write.
        let mut report: Option<SeedReport> = None;
        let outcome = self.store.write_tx(&mut |tx| {
            report = Some(tx.master_import().import_masters(
                req.content.as_bytes(),
                &file,
                &run,
            )?);
            Err(AppError::internal(PREVIEW_ROLLBACK))
        });
        let report = match (outcome, report) {
            (Err(_), Some(report)) => report,
            (Err(error), None) => return Err(error),
            (Ok(()), _) => return Err(AppError::internal("the preview was not rolled back")),
        };
        Ok(MastersImportPreviewResponse {
            company_name: file.company.name.clone(),
            generated_from: file.generated_from.clone(),
            can_apply: true,
            blocked_reason: None,
            counts: counts(&report),
            errors: Vec::new(),
            issues: report.issues,
        })
    }

    /// Import a package. One transaction (rule 2): masters, the import run, the audit row
    /// and the idempotency record commit together or not at all.
    pub fn masters_import_apply(
        &self,
        ctx: &Ctx,
        req: MastersImportApplyRequest,
    ) -> AppResult<MastersImportApplyResponse> {
        let actor = self.authorize(ctx, Some(MASTERS_IMPORT))?;
        let file = parse_package(&req.content)?;
        let errors = seed::validate(&file);
        if !errors.is_empty() {
            return Err(validation(&errors));
        }
        let source = source_name(req.file_name.as_deref());
        let at = self.now_iso();
        self.write(|tx| {
            idempotent(
                tx,
                &req.client_request_id,
                "masters_import_apply",
                actor.user_id,
                &at,
                || {
                    let run = MasterImportRun {
                        source_name: &source,
                        actor_user_id: actor.user_id,
                        client: ctx.client.as_deref(),
                        app_version: &self.app_version,
                    };
                    let report =
                        tx.master_import()
                            .import_masters(req.content.as_bytes(), &file, &run)?;
                    Ok(MastersImportApplyResponse {
                        company_name: file.company.name.clone(),
                        source_name: source.clone(),
                        applied_at: at.clone(),
                        counts: counts(&report),
                        issues: report.issues,
                    })
                },
            )
        })
    }
}

/// The package as parsed JSON. A file that is not a package is `INVALID_FILE`; a package
/// that parses but breaks a rule is reported by [`seed::validate`].
fn parse_package(content: &str) -> AppResult<SeedFile> {
    if content.len() > MAX_PACKAGE_BYTES {
        return Err(AppError::invalid(
            "content",
            "PACKAGE_TOO_LARGE",
            format!(
                "The file is larger than {} MB",
                MAX_PACKAGE_BYTES / (1024 * 1024)
            ),
        ));
    }
    if content.trim().is_empty() {
        return Err(AppError::invalid(
            "content",
            "INVALID_FILE",
            "The file is empty",
        ));
    }
    serde_json::from_str::<SeedFile>(content).map_err(|e| {
        AppError::invalid(
            "content",
            "INVALID_FILE",
            format!("This is not a Storeline master data file: {e}"),
        )
    })
}

fn validation(errors: &[String]) -> AppError {
    AppError::fields(
        errors
            .iter()
            .map(|message| FieldError {
                field: "content".to_string(),
                line_no: None,
                code: "VALIDATION".to_string(),
                message: message.clone(),
            })
            .collect(),
    )
}

/// The file name only (no folder), trimmed and cut to a sensible length.
fn source_name(file_name: Option<&str>) -> String {
    let base = file_name
        .unwrap_or_default()
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or_default()
        .trim();
    if base.is_empty() {
        return DEFAULT_SOURCE_NAME.to_string();
    }
    base.chars().take(MAX_SOURCE_NAME).collect()
}

fn counts(report: &SeedReport) -> Vec<MastersImportCount> {
    let n = |v: u64| i64::try_from(v).unwrap_or(i64::MAX);
    report
        .rows
        .iter()
        .map(|r| MastersImportCount {
            entity: r.entity.to_string(),
            file: n(r.file),
            inserted: n(r.inserted),
            updated: n(r.updated),
            unchanged: n(r.unchanged),
            rejected: n(r.rejected),
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn source_name_keeps_only_the_file_name() {
        assert_eq!(
            source_name(Some("C:\\Users\\me\\masters.json")),
            "masters.json"
        );
        assert_eq!(source_name(Some("/home/me/x.slmasters")), "x.slmasters");
        assert_eq!(source_name(Some("   ")), DEFAULT_SOURCE_NAME);
        assert_eq!(source_name(None), DEFAULT_SOURCE_NAME);
    }

    #[test]
    fn a_non_package_is_invalid_file() {
        let error = parse_package("{\"hello\": 1}").unwrap_err();
        assert_eq!(error.code, sl_contract::ErrorCode::Validation);
        assert!(error.message.contains("not a Storeline master data file"));
    }
}
