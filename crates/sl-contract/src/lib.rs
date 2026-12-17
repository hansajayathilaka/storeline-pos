//! `sl-contract` — typed request/response DTOs, error codes, permission names and
//! the command list (backend plan §4.3).
//!
//! Every DTO derives `Serialize`, `Deserialize` and `ts_rs::TS`. Requests deny
//! unknown fields; optional request fields are `field?: T` in TypeScript;
//! nullable response fields are `T | null`. Money, quantity, basis points and ids
//! are integers (`i64`/`i32`), exported as TypeScript `number`
//! (`cargo xtask codegen` sets the large-int binding to `number`).
//!
//! The TypeScript files in `ui/src/lib/api/generated/` are produced from this
//! crate by `cargo xtask codegen`; never edit them by hand (CLAUDE.md rule 6).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod admin;
pub mod audit;
pub mod auth;
pub mod backup;
pub mod cash_up;
pub mod cheques;
pub mod commands;
pub mod commission;
pub mod common;
pub mod error;
#[cfg(feature = "export")]
pub mod export;
pub mod gl;
pub mod insurance;
pub mod items;
pub mod labels;
pub mod masters;
pub mod parties;
pub mod payables;
pub mod permissions;
pub mod print;
pub mod purchasing;
pub mod quotations;
pub mod receivables;
pub mod recurring;
pub mod refdata;
pub mod reports;
pub mod returns;
pub mod sales;
pub mod stock;
pub mod tax;

pub use commands::{Access, COMMANDS, CommandInfo};
pub use error::{ApiError, ErrorCode};

/// Every request and response type, so adapters and the command macro can name
/// them unqualified (`use sl_contract::dto::*`).
pub mod dto {
    pub use crate::admin::*;
    pub use crate::audit::*;
    pub use crate::auth::*;
    pub use crate::backup::*;
    pub use crate::cash_up::*;
    pub use crate::cheques::*;
    pub use crate::commission::*;
    pub use crate::common::*;
    pub use crate::error::*;
    pub use crate::gl::*;
    pub use crate::insurance::*;
    pub use crate::items::*;
    pub use crate::labels::*;
    pub use crate::masters::*;
    pub use crate::parties::*;
    pub use crate::payables::*;
    pub use crate::permissions::PermissionDef;
    pub use crate::print::*;
    pub use crate::purchasing::*;
    pub use crate::quotations::*;
    pub use crate::receivables::*;
    pub use crate::recurring::*;
    pub use crate::refdata::*;
    pub use crate::reports::*;
    pub use crate::returns::*;
    pub use crate::sales::*;
    pub use crate::stock::*;
    pub use crate::tax::*;
}
