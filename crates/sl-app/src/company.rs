//! F02-FR-001 company profile: read by every user (print headers), edited
//! with `settings.edit`.

use crate::app::{App, Diff};
use crate::auth::require_text;
use crate::ctx::Ctx;
use crate::error::{AppError, AppResult};
use sl_contract::dto::{CompanyProfile, CompanyUpdateRequest, Empty};
use sl_contract::permissions::SETTINGS_EDIT;

impl App {
    pub fn company_get(&self, ctx: &Ctx, _req: Empty) -> AppResult<CompanyProfile> {
        self.authorize(ctx, None)?;
        Ok(self.read(|tx| tx.company().get())?.unwrap_or_default())
    }

    pub fn company_update(
        &self,
        ctx: &Ctx,
        req: CompanyUpdateRequest,
    ) -> AppResult<CompanyProfile> {
        let actor = self.authorize(ctx, Some(SETTINGS_EDIT))?;
        let business_name = require_text("business_name", &req.business_name, "Business name")?;
        let t = |s: &str| s.trim().to_string();
        let at = self.now_iso();
        self.write(|tx| {
            let before = tx.company().get()?.unwrap_or_default();
            if req.row_version.is_some_and(|v| v != before.row_version) {
                return Err(AppError::stale("company profile"));
            }
            let after = CompanyProfile {
                business_name: business_name.clone(),
                proprietor: t(&req.proprietor),
                address1: t(&req.address1),
                address2: t(&req.address2),
                address3: t(&req.address3),
                phone1: t(&req.phone1),
                phone2: t(&req.phone2),
                email: t(&req.email),
                registration_no: t(&req.registration_no),
                tax_registration_no: t(&req.tax_registration_no),
                tagline: t(&req.tagline),
                document_footer: t(&req.document_footer),
                row_version: before.row_version,
            };
            let mut diff = Diff::default();
            macro_rules! cmp {
                ($($f:ident),*) => { $( diff.field(stringify!($f), &before.$f, &after.$f); )* };
            }
            cmp!(
                business_name,
                proprietor,
                address1,
                address2,
                address3,
                phone1,
                phone2,
                email,
                registration_no,
                tax_registration_no,
                tagline,
                document_footer
            );
            if !diff.is_empty() {
                tx.company().save(&after, &at, actor.user_id)?;
                let mut rec = self.audit_record(ctx, actor.user_id, "company.updated", "company");
                rec.entity_id = Some(1);
                rec.diff_json = diff.to_json();
                tx.audit().insert(&rec)?;
            }
            Ok(tx.company().get()?.unwrap_or_default())
        })
    }
}
