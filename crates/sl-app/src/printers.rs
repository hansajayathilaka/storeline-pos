//! F02-FR-004 printer profiles and the document → printer map (read side;
//! editing arrives with the print slice).

use crate::app::App;
use crate::ctx::Ctx;
use crate::error::AppResult;
use sl_contract::dto::{DocumentPrinterMapResponse, Empty, PrinterProfilesListResponse};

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
