#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

//! `sl-app` — use-case services, ports (traits) and authorisation.
//!
//! Populated from slice 3 of the backend plan (see `docs/04-plan/backend-m0-m2-plan.md` §4.2).

// Rule 4: no floating point for money or quantity (backend plan §2).
#![deny(clippy::float_arithmetic)]

pub mod seed;
