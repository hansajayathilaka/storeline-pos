//! TypeScript export of the contract (`cargo xtask codegen`, backend plan §7).
//! Only built with the `export` feature.

use crate::dto::*;
use std::path::Path;
use ts_rs::{Config, TS};

/// Write one `.ts` file per DTO (and its dependencies) into `dir`.
pub fn export_types(dir: &Path) -> Result<(), ts_rs::ExportError> {
    let cfg = Config::new().with_large_int("number").with_out_dir(dir);
    macro_rules! export_commands {
        ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
            $( <$req as TS>::export_all(&cfg)?; <$res as TS>::export_all(&cfg)?; )*
        };
    }
    crate::for_each_command!(export_commands);
    // Types the client needs that no command names directly.
    ApiError::export_all(&cfg)?;
    ErrorCode::export_all(&cfg)?;
    FieldError::export_all(&cfg)?;
    Warning::export_all(&cfg)?;
    ValidateResponse::<Empty>::export_all(&cfg)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exports_every_command_type() {
        let dir = std::env::temp_dir().join(format!("sl-contract-export-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        export_types(&dir).unwrap();
        for c in crate::COMMANDS {
            assert!(
                dir.join(format!("{}.ts", c.request)).exists(),
                "{}",
                c.request
            );
            assert!(
                dir.join(format!("{}.ts", c.response)).exists(),
                "{}",
                c.response
            );
        }
        let session = std::fs::read_to_string(dir.join("Session.ts")).unwrap();
        assert!(!session.contains("bigint"), "{session}");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
