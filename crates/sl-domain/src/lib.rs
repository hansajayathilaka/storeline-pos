//! `sl-domain` — pure domain rules and value objects.
//!
//! No I/O, no serde, no async. Dependencies are limited to `thiserror` and
//! `time` (enforced by `cargo xtask check-deps`). Money, quantity and
//! percentage are integer-backed; floating point is forbidden (rule 4).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]
// Rule 4: no floating point for money or quantity (backend plan §2).
#![deny(clippy::float_arithmetic)]

pub mod auth;
pub mod backup_retention;
pub mod bank_rec;
pub mod barcode;
pub mod cash_up;
pub mod cheques;
pub mod code;
pub mod commission;
pub mod date;
pub mod fifo;
pub mod gl;
pub mod ids;
pub mod item_rules;
pub mod line_math;
pub mod money;
pub mod numbering;
pub mod party_rules;
pub mod payables;
pub mod pct;
pub mod price_code;
pub mod pricing;
pub mod purchasing;
pub mod qty;
pub mod quotations;
pub mod receivables;
pub mod recurring;
pub mod reports;
pub mod returns;
pub mod sales;
pub mod settings;
pub mod stock;
pub mod tax;
