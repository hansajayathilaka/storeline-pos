//! F22 data import (`sl-cli import`): read the decoded legacy extract read-only, plan
//! the masters and open balances, and write them into a new database.
//!
//! The steps are [`source`] (read and hash), [`plan`] (clean, convert, dedupe and
//! record issues; pure), [`write`] (one transaction) and [`report`] (the
//! reconciliation). [`convert`] holds the unit and text rules.

pub mod convert;
pub mod export;
pub mod plan;
pub mod report;
pub mod source;
pub mod write;

pub use plan::{Gap, Issue, Options, Plan, Severity, build};
pub use source::{Extract, Source, hash_sources, locate};
pub use write::{RunInfo, Written, apply, ensure_fresh};
