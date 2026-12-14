//! `sl-domain` — pure domain rules and value objects.
//!
//! No I/O, no serde, no async. Dependencies are limited to `thiserror`, `time`
//! and `rust_decimal` (enforced by `cargo xtask check-deps`). Money, quantity and
//! percentage are integer-backed; floating point is forbidden (rule 4).

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

pub mod auth;
pub mod barcode;
pub mod code;
pub mod date;
pub mod fifo;
pub mod ids;
pub mod item_rules;
pub mod line_math;
pub mod money;
pub mod numbering;
pub mod party_rules;
pub mod pct;
pub mod price_code;
pub mod pricing;
pub mod qty;
pub mod settings;
