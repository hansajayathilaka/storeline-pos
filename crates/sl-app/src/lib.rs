#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

//! `sl-app` — use-case services, ports (traits) and authorisation
//! (backend plan §4.2).
//!
//! Services are synchronous methods on [`App`], named after their commands.
//! They check permissions first (SEC-006), run every change in one store
//! transaction with its audit row (rules 2 and SEC-008) and know nothing
//! about SQLite, HTTP or Tauri (rule 1).

// Rule 4: no floating point for money or quantity (backend plan §2).
#![deny(clippy::float_arithmetic)]

pub mod app;
pub mod audit;
pub mod auth;
pub mod backups;
mod bank_rec;
pub mod cash_up;
pub mod cheques;
pub mod commission;
pub mod company;
pub mod ctx;
mod customer_notes;
pub mod customers;
mod documents;
pub mod error;
pub mod gl_accounts;
mod gl_books;
pub mod gl_entries;
pub mod gl_periods;
pub mod gl_reports;
pub mod gl_year;
pub mod insurance;
pub mod inventory;
pub mod items;
pub mod labels;
pub mod ledger;
pub mod masters;
pub mod mechanics;
pub mod number_series;
pub mod payables;
pub mod ports;
pub mod print;
pub mod printers;
pub mod purchase_return;
pub mod purchasing;
pub mod quotations;
pub mod receivables;
pub mod recurring;
pub mod refdata;
pub mod render;
pub mod reports;
pub mod roles;
pub mod sales;
pub mod sales_return;
pub mod seed;
pub mod settings;
pub mod stock_adjust;
pub mod stock_count;
pub mod stock_query;
pub mod stock_reports;
pub mod suppliers;
pub mod tax;
mod tax_settle;
pub mod users;

pub use app::{App, AppDeps, SYSTEM_USER_ID};
pub use ctx::{Actor, Ctx};
pub use error::{AppError, AppResult};
