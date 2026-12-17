//! The master-data package import (F22, the UI path): the seed writer of
//! `crate::seed`, run inside the service's transaction.

use super::SqlTx;
use crate::seed::{self, SeedError, SeedOptions};
use sl_app::error::{AppError, AppResult};
use sl_app::masters::POSTED_DOCUMENTS_MESSAGE;
use sl_app::ports::{MasterImportRepo, MasterImportRun};
use sl_app::seed::{SeedFile, SeedProfile, SeedReport};

impl MasterImportRepo for SqlTx<'_> {
    fn posted_documents_exist(&self) -> AppResult<bool> {
        seed::has_posted_documents(self.conn).map_err(AppError::from)
    }

    fn import_masters(
        &self,
        bytes: &[u8],
        file: &SeedFile,
        run: &MasterImportRun<'_>,
    ) -> AppResult<SeedReport> {
        let options = SeedOptions {
            profile: SeedProfile::Base,
            allow_demo_users: false,
            dry_run: false,
            source_name: run.source_name,
            app_version: run.app_version,
            actor_user_id: run.actor_user_id,
            audit_action: "masters.imported",
            client: run.client,
            // The company address, phones and registration numbers the owner entered
            // stay; a package only sets the name.
            keep_company_details: true,
        };
        let digest = seed::sha256_hex(bytes);
        seed::import_on(self.conn, file, &digest, &options).map_err(seed_error)
    }
}

/// Map the seed writer's errors to the application's (`VALIDATION`, `CONFLICT`, `INTERNAL`).
fn seed_error(e: SeedError) -> AppError {
    match e {
        SeedError::Invalid(errors) => AppError::invalid("content", "VALIDATION", errors.join("; ")),
        SeedError::HasPostedDocuments => AppError::conflict(POSTED_DOCUMENTS_MESSAGE)
            .with_details(serde_json::json!({ "reason": "POSTED_DOCUMENTS" })),
        SeedError::DemoUsersNotAllowed => AppError::internal("demo users are not allowed"),
        SeedError::Hash(message) => AppError::internal(message),
        SeedError::Db(e) => AppError::from(e),
    }
}
