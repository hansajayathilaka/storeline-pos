# Backend Implementation Plan — M0 to M2 (first backend phase)

The UI prototype runs on a `MockTransport` ([ui-prototype.md](ui-prototype.md)). This plan builds the real Rust backend underneath it. The work is split into seven slices. Each slice leaves `cargo xtask ci` green and can be built overnight by one agent.

**Sources:** [CLAUDE.md](../../CLAUDE.md) rules 1–11, [architecture.md](../02-architecture/architecture.md), [data-conventions.md](../02-architecture/data-conventions.md), [data-model-overview.md](../02-architecture/data-model-overview.md), [security.md](../02-architecture/security.md), [tech-stack.md](tech-stack.md), [roadmap.md](roadmap.md), and feature specs F01–F06, F13–F15, F19–F22. If this plan and a spec disagree, the spec wins. Any spec change found here is made with the `edit-spec` skill in the slice that needs it (§11). Owner decisions D1–D13 are not changed.

**Toolchain at plan time:** rustc 1.100.1, cargo-nextest 0.9.152, Node 22.14, pnpm 12.29. Library APIs named below (`rusqlite_migration`, `ts-rs`, `rust-embed`, `barcoders`, `axum`) have not been checked against current docs. Check each one at implementation time.

## 1. Scope

| In scope (this plan) | Later (not in these slices) |
|---|---|
| M0: workspace, crates, `xtask` (`check-deps`, `codegen`, `ci`), toolchain pin, lints, HTTP adapter + `sl-server`, Tauri adapter **placeholder** | Tauri shell and `TauriTransport` wiring (slice 8, before the M0 exit demo) |
| M1 parts: F01 auth/roles/sessions/approvals, F02 company/settings/number series/printer profiles, F21 audit write + chain verify, F20 pre-migration backup + `sl-cli backup` | F20 scheduler, rotation, restore UI (M1 completion) |
| M2 parts: F03 reference lists, F04 items + FTS5 search, F10/F12/F15 master records, `stock_on_hand` | F16 chart of accounts, journal and posting engine (roadmap M2; separate slice, §12 D-2) |
| Schema for the stock ledger core, sales invoice core and GRN core, ready for M3/M4 | Posting services: `Inventory::issue/receive`, `grn_post`, `sales_invoice_post` (M3/M4) |
| F19/F14 renderers: dot-matrix invoice, thermal receipt, tag sheet, A4/thermal labels, price code, barcodes, goldens | Windows RAW spooler send (spike S2), A4/A5 PDF engine (spike S3) |
| Fixture seed pipeline and `sl-cli seed` | F22 legacy importer (`sl-cli import`, M6) |

## 2. Workspace (slice 1)

```
Cargo.toml              [workspace] resolver = "3", members = crates/*, xtask; [workspace.package] version, edition = "2024", rust-version
                        [workspace.dependencies] every shared crate pinned once; [workspace.lints]
rust-toolchain.toml     channel = "1.100.1", components = ["rustfmt", "clippy"], profile = "minimal"
deny.toml               licences (MIT/Apache-2.0/BSD/ISC/Unicode/Zlib), advisories deny, bans: multiple-versions = warn
.cargo/config.toml      [alias] xtask = "run -p xtask --"
crates/sl-domain  sl-contract  sl-app  sl-infra-sqlite  sl-infra-print  sl-infra-backup
crates/sl-adapter-http  sl-adapter-tauri  sl-server  sl-cli  sl-testkit (dev-only)
xtask/
fixtures/seed/          storeline-seed.v1.json (+ README.md on how it is produced)
```

**Lints (`[workspace.lints]`)**: `rust.unsafe_code = "forbid"` (except `sl-infra-print` Windows spooler module, `#[allow]` scoped), `rust.unused_must_use = "deny"`, `clippy.all = "deny"`, `clippy.pedantic = "warn"` (allow `module_name_repetitions`, `missing_errors_doc`), `clippy.unwrap_used = "deny"`, `clippy.expect_used = "deny"`, `clippy.float_arithmetic = "deny"` in `sl-domain` and `sl-app` (rule 4), `clippy.print_stdout = "deny"` outside `sl-cli`/`xtask`. Tests use `#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]`.

**Profiles:** `dev` with `opt-level = 1` for deps (`[profile.dev.package."*"] opt-level = 2`, so bundled SQLite and argon2 are fast in tests); `release` with `lto = "thin"`, `codegen-units = 1`, `strip = "symbols"`, `panic = "unwind"` (adapters catch panics, architecture §9); `profile.test` inherits dev.

**Dependency direction** (`cargo xtask check-deps`, reads `cargo metadata`, normal + build deps only):

| Crate | Allowed workspace deps | Forbidden external deps |
|---|---|---|
| `sl-domain` | none | anything except `thiserror`, `time`, `rust_decimal` (allow-list) |
| `sl-contract` | none | anything except `serde`, `serde_json`, `ts-rs`, `uuid`, `time` |
| `sl-app` | `sl-domain`, `sl-contract` | `rusqlite`, `axum`, `tokio`, `tauri`, `hyper`, `tower*` |
| `sl-infra-*` | `sl-app`, `sl-domain`, `sl-contract` | `axum`, `tokio`, `tauri`; no infra → infra edges except `sl-infra-sqlite → sl-infra-backup` |
| `sl-adapter-http` | `sl-app`, `sl-contract` | any `sl-infra-*`, `tauri`, `rusqlite` |
| `sl-adapter-tauri` | `sl-app`, `sl-contract` | any `sl-infra-*`, `axum`, `rusqlite` |
| `sl-server`, `sl-cli`, `src-tauri` | anything (composition roots) | `sl-server` must not depend on `tauri` |
| `sl-testkit` | dev-dependency only; never a normal dep of a shipped crate | |

## 3. Data layer

### 3.1 Connections and pragmas
`sl-infra-sqlite::Db::open(path, mode)`: one writer `Connection` behind `parking_lot::Mutex`, plus a pool of 4 read-only connections (`SQLITE_OPEN_READ_ONLY`, `query_only = ON`). Pragmas at open: `journal_mode = WAL`, `foreign_keys = ON`, `synchronous = FULL`, `busy_timeout = 5000`, `temp_store = MEMORY`, `cache_size = -32000`. Tests use `Db::open_in_memory()`. It runs the same migrations and uses a shared-cache URI so readers see the writer.

### 3.2 Migrations
- Files: `crates/sl-infra-sqlite/migrations/NNNN_<name>.sql`, listed in order in `migrations.rs` as a `static` array of `include_str!` (explicit list, not directory scanning) and run with `rusqlite_migration` (`user_version` based).
- `migrations/CHECKSUMS` holds the SHA-256 of every applied file. Test `migrations_are_append_only` fails if a listed file's hash changes or a file is missing from the list. This enforces "never edit an applied migration".
- Start-up order (`sl-infra-sqlite::bootstrap`): open → read `user_version` → if behind and the DB is not new: **pre-migration backup** through `sl-infra-backup` (online backup API → `backups/pre-upgrade/shop_<from>_<to>_<YYYYMMDD_HHMM>.db` + JSON manifest, `PRAGMA integrity_check`) → migrate → `PRAGMA foreign_key_check` → insert a `backup_runs` row of kind `PRE_UPGRADE` → audit `schema.migrated`. On any failure: close, restore the backup file, return `MigrationFailed` (NFR-REL-006, F20-FR-010).
- Rebuilding a table to add an FK later uses the SQLite 12-step procedure inside its own new migration (`foreign_keys = OFF` around it, then `foreign_key_check`).

### 3.3 Column conventions
Money `INTEGER` cents · qty `INTEGER` thousandths · pct `INTEGER` bp (`*_bp`) · date `TEXT` `YYYY-MM-DD` with `CHECK (x GLOB '[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]')` · timestamp `TEXT` ISO-8601 UTC (`…Z`) · bool `INTEGER CHECK (x IN (0,1))` · enum `TEXT CHECK (x IN (…))` · codes `TEXT` upper-case, `CHECK (code = upper(code) AND length(code) BETWEEN 1 AND 20)`.
Shorthand below: **[M]** = `created_at TEXT NOT NULL, created_by INTEGER NOT NULL REFERENCES users(id), updated_at TEXT, updated_by INTEGER REFERENCES users(id), row_version INTEGER NOT NULL DEFAULT 1, is_active INTEGER NOT NULL DEFAULT 1`. **[D]** = `status, business_date TEXT NOT NULL, posted_at TEXT, posted_by INTEGER REFERENCES users(id), printed_count INTEGER NOT NULL DEFAULT 0, client_request_id TEXT UNIQUE, created_at, created_by`.
**Cross-milestone references** (`cheque_id`, `gl_account_id`, `tax_code_id`, `cash_account_id`) are plain `INTEGER NULL` columns marked `-- FK: <table> (added in M3–M5)`. The migration that creates the parent table rebuilds the child table to add the FK. No shop database exists before go-live (M6), and none of these columns is written before its parent exists.

### 3.4 Migration set

| # | File | Tables / content |
|---|---|---|
| 0001 | `auth` | `users` (id, code TEXT UNIQUE, full_name, password_hash TEXT NULL, pin_hash TEXT NULL, is_system INTEGER DEFAULT 0, failed_attempts INTEGER DEFAULT 0, locked_until TEXT NULL, default_printer_profile_id INTEGER NULL, last_login_at TEXT NULL, [M]) · `roles` (id, code UNIQUE, name, is_system, allow_pin_login INTEGER, idle_minutes INTEGER, backdate_days INTEGER DEFAULT 0, [M]) · `role_permissions` (role_id FK, permission TEXT, PK(role_id, permission)) · `user_roles` (user_id FK, role_id FK, PK) · `sessions` (id, token_hash BLOB UNIQUE, user_id FK, client TEXT, started_at, last_seen_at, ended_at NULL, end_reason TEXT NULL CHECK IN ('LOGOUT','IDLE','RESTART','SWITCH')) · `owner_recovery` (id, code_hash, created_at, used_at NULL) · `approvals` (id, token_hash BLOB UNIQUE, action TEXT, approver_id FK, requested_by FK, reason TEXT NOT NULL, created_at, expires_at, used_at NULL, used_source_type NULL, used_source_id NULL) · `idempotency_keys` (client_request_id TEXT PK, command TEXT, user_id, response_json TEXT, created_at). Seeds the reserved user `SYSTEM` (id 1, `is_system = 1`, no secrets, cannot log in) used as `created_by` for migrations, seed and scheduled jobs. |
| 0002 | `company_settings_printing` | `company_profile` (id = 1 CHECK, name, proprietor, address1..3, phone1, phone2, email, br_no, tax_reg_no, tagline, footer, logo BLOB NULL, updated_at, updated_by, row_version) · `settings` (key TEXT PK, value_json TEXT, updated_at, updated_by): **overrides only**, defaults live in the code catalogue (§4.1) · `number_series` (code TEXT PK, prefix, next_number INTEGER ≥ 1, padding INTEGER, reset_policy NEVER/YEARLY, last_reset_year NULL, row_version) seeded with all data-conventions §3 defaults · `printer_profiles` (id, name UNIQUE, kind DOT_MATRIX/THERMAL/A4/A5/PDF, os_printer_name, columns INTEGER NULL CHECK IN (42,48,80,100,136), lines_per_page NULL, condensed INTEGER, cut_paper INTEGER, drawer_kick INTEGER, options_json, [M]) · `document_printer_map` (doc_type, user_id NULL, printer_profile_id FK, copies, UNIQUE(doc_type, user_id)) · `document_templates` (id, doc_type, printer_kind, name, version, source TEXT, is_builtin, is_default, created_at, created_by) · `print_log` (id, doc_type, doc_id, template_id, template_version, printer_profile_id, user_id, copy_no, is_reprint, printed_at, status OK/FAILED, error NULL) |
| 0003 | `audit_backup_import` | `audit_log` (id, at, user_id, approver_id NULL, action, entity_type, entity_id NULL, entity_code NULL, summary, diff_json NULL, client, app_version, prev_hash BLOB, hash BLOB) + triggers `audit_log_no_update`/`audit_log_no_delete` (`RAISE(ABORT, 'append-only')`) · `backup_runs` (F20 §5 columns, kind AUTO/MANUAL/PRE_UPGRADE/SAFETY) · `import_runs`, `import_issues` (F22 §7; used by `sl-cli seed` too, mode `SEED`) |
| 0004 | `refdata` | `categories` (id, name, name_key, short_code TEXT UNIQUE NULL, parent_id NULL FK, default_margin_bp NULL, [M], UNIQUE(name)) · `makes` (id, name UNIQUE, name_key, [M]) · `vehicle_brands` (id, name UNIQUE, name_key, [M]) · `vehicle_models` (id, brand_id FK, name, name_key, short_code NULL, vehicle_type TEXT CHECK IN ('M','T') , [M], UNIQUE(brand_id, name)) · `countries` (id, name UNIQUE, [M]) · `units` (code TEXT PK, name, allows_decimal, is_active) seeded PCS, SET, PAIR, L, M, KG, HR · `banks` (id, code UNIQUE, name, [M]) seeded with the licensed commercial banks · `tax_codes` placeholder is **not** created (F17) |
| 0005 | `parties` | `customer_groups` (id, code UNIQUE, name, default_discount_bp DEFAULT 0) seeded RETAIL/MECHANIC/TRADE/OTHER · `customers` (F10 §6: id, code UNIQUE, name, address1..3, city, contact_person, mobile, phone, email, nic_br_no, group_id FK, credit_limit INTEGER DEFAULT 0, credit_days INTEGER, on_hold, notes, [M]) · `suppliers` (F12 §6 + `short_name TEXT` for tags, [M]) · `commission_schemes` (F15 §6 header only, so `mechanics.scheme_id` has a real FK) · `mechanics` (F15 §6: id, code UNIQUE, name, garage_name, area, mobile, nic, scheme_id FK NULL, customer_id FK NULL, notes, [M]) |
| 0006 | `items` | `items` (F04 §6: id, code UNIQUE, part_no, description CHECK length ≤ 80, make_id, category_id, country_id FK NULL, unit FK units(code), is_stock, bin_location, selling_price ≥ 0, min_price NULL, last_cost, last_supplier_price NULL, last_supplier_discount_bp, margin_bp, preferred_supplier_id, last_supplier_id FK NULL, reorder_level, reorder_qty, tax_code_id `-- FK: tax_codes (M5)`, notes, is_sundry INTEGER, [M], CHECK(min_price IS NULL OR min_price ≤ selling_price)) · `item_barcodes` (id, item_id FK, barcode UNIQUE, kind EAN13/UPC/CODE128/INTERNAL, is_primary) · `item_fitments` (id, item_id, vehicle_brand_id NULL, vehicle_model_id NULL, is_universal, CHECK(is_universal = 1 OR vehicle_brand_id IS NOT NULL)) · `item_equivalents` (item_id_a < item_id_b CHECK, note, PK(a, b)) · `item_price_history` (id, item_id, changed_at, changed_by, field SELLING_PRICE/MIN_PRICE/LAST_COST/MARGIN, old_value, new_value, source MANUAL/GRN/BULK/IMPORT/COUNT, source_id NULL) + append-only triggers. Seeds the built-in "Sundry" item (`is_stock = 0`, `is_sundry = 1`). Indexes: `items(category_id)`, `items(make_id)`, `items(bin_location)`, `items(part_no)`. |
| 0007 | `items_fts` | `items_fts` FTS5 (code, part_no, description, make, category, vehicles, bin_location, barcodes; `tokenize = 'unicode61 remove_diacritics 2'`, `prefix = '2 3 4'`), rowid = `items.id`. Maintained by `ItemRepo` in the same transaction (not triggers: the row needs joins over make, category, fitments, barcodes); `fts_rebuild()` for maintenance and after seeding. |
| 0008 | `stock_core` | `stock_movements` (F05 §7; type CHECK of §4.5 types, qty ≠ 0, `reversal_of_id` FK self) + no-update/no-delete triggers · `stock_balances` (item_id PK FK, qty, value, last_in_date, last_out_date) · `cost_layers` (F05 §7, `qty_remaining` 0 ≤ x ≤ qty_in) · `cost_layer_consumptions` (F05 §7, unit_cost stored as **cents × 10⁴** in `unit_cost_e4 INTEGER`, data-conventions §2 FIFO 4 extra decimals) + triggers that allow only `settled_by_layer_id`/`settled_at` to change · index `cost_layers(item_id, business_date, id) WHERE qty_remaining > 0` |
| 0009 | `sales_core` | `sales_invoices` (F06 §6 + [D]; status DRAFT/POSTED/VOID; `approval_id` FK approvals) · `sales_invoice_lines` (F06 §6; `tax_code_id` deferred FK; `stock_movement_id` FK) · `sales_tenders` (id, invoice_id, kind CASH/CHEQUE/CARD/ON_ACCOUNT, amount > 0, `cheque_id` deferred FK, reference, partial unique index: one ON_ACCOUNT per invoice) · `sales_drafts` (id TEXT PK uuid, user_id, kind INVOICE, payload_json, updated_at) · trigger: a POSTED invoice may change only `printed_count`, `status → VOID`, `void_reason`, `voided_by`, `voided_at`; lines/tenders are append-only. `cash_ups` deferred to M4. |
| 0010 | `grn_core` | `grns` (F13 §6 + [D]; UNIQUE(number); index (supplier_id, supplier_invoice_no) for the F13-AC-006 warning) · `grn_lines` (F13 §6 columns as listed, incl. `previous_selling_price`, `update_price`, `label_qty`) · `grn_extra_costs` (F13 §6; `gl_account_id` deferred FK) · `grn_drafts` (same shape as `sales_drafts`). Purchase returns deferred to M3. |
| 0011 | `labels` | `label_templates` (id, name UNIQUE, kind DOT_MATRIX/A4_SHEET/THERMAL, layout_json, version, is_builtin, is_default, [M]) seeded with the three F14-FR-003 built-ins (§6.3) · `label_jobs` (F14 §6 + `printer_profile_id`, `status DRAFT/PRINTED/FAILED`) · `label_job_lines` (id, job_id, line_no, item_id, qty, printed_values_json) · `label_sheet_state` (template_id PK, next_position) |
| 0012 | `system_roles` | Seeds the five system roles and their permissions from users-and-roles §2 (`◐` entries become separate permissions: `customers.create`, `reports.sales.own_day`). Test `roles_seed_matches_permission_matrix` compares the result with the `sl-contract` catalogue. |

The F16 slice adds `0013_gl_core` (and rebuilds `grn_extra_costs` for the FK). The column list for every table above is checked against its spec section by test `schema_matches_spec_columns` in `sl-infra-sqlite/tests/schema.rs` (a hand-kept table → columns list).

## 4. Rust module breakdown

### 4.1 `sl-domain` (pure; no I/O, no serde)
| Module | Content | Tests (names carry spec ids) |
|---|---|---|
| `money.rs` | `Money(i64)` cents: `checked_add/sub`, `neg`, `mul_qty(Qty) -> Money` (i128 intermediate, round half up, ties away from zero for negatives), `apply_bp(Pct)`, `trunc_rupees()`, `sum` | `dc2_line_amount_round_half_up`, `dc2_discount_amount_round_half_up`, proptest `dc2_prop_mul_qty_matches_i128_reference` |
| `qty.rs`, `pct.rs` | `Qty(i64)` thousandths (`is_whole`, `check_unit(allows_decimal)`), `Pct(i32)` bp | `f04_fr_003_decimal_qty_refused_for_whole_unit` |
| `date.rs` | `DateYmd` (wraps `time::Date`, parse/format `YYYY-MM-DD`), `Timestamp` (UTC `OffsetDateTime`), `colombo_offset()` | `dc7_future_business_date_refused` |
| `ids.rs` | `id_newtype!` macro: `UserId`, `RoleId`, `ItemId`, `CustomerId`, `SupplierId`, `MechanicId`, `CategoryId`, … | — |
| `code.rs` | `BusinessCode::parse` (trim, upper, ≤ 20, charset per kind), `name_key` (lower, strip spaces/punctuation) | `f01_br_001_user_code_charset_and_length`, `f04_br_001_item_code_upper_case_with_spaces`, `f03_fr_005_duplicate_key_ignores_case_space_punct` |
| `numbering.rs` | `SeriesFormat { prefix, padding }`, `format(n)`, `next_for_year(reset_policy, last_reset_year, year)`, `validate_new_next(new, last_used)` | `f02_ac_002_number_series_below_last_used_refused`, `f02_fr_002_yearly_reset_restarts_at_1` |
| `pricing.rs` | `unit_cost(price, disc_bp)`, `discount_from_cost`, `retail_round(Money)`, `selling_from_margin(cost, margin_bp, rounding)`, `margin_bp_of(cost, price)` | `f13_br_003_retail_round_bands`, `f13_ac_001_price_500_disc_10_margin_35_sells_605`, `f13_ac_002_cost_120_m25_is_150_cost_101_m30_is_130`, `f13_br_002_price_up_to_rs10_kept_to_cents`; proptests: result ends in 0/5 rupees, `|Δ| ≤ Rs 3`, monotonic, idempotent |
| `line_math.rs` | `net_unit_price`, `line_amount`, `spread_invoice_discount` (largest remainder), `invoice_rounding(NONE/RS1/CENTS50)` | `f06_br_001_line_amount_round_qty_times_net`, `f06_fr_007_invoice_discount_spread_sums_exactly`, proptest on spread |
| `price_code.rs` | `PriceCodeKey::parse` (10 distinct A–Z letters), `encode(Money)` per F14-BR-001/002, `decode(&str)` | `f14_ac_001_price_605_cost_450_reads_rba_hab`, `f14_ac_002_price_607_rounds_to_605_rba`, `f14_fr_005_key_needs_ten_distinct_letters`, proptest `f14_br_001_decode_encode_roundtrip` |
| `barcode.rs` | `ean13_check_digit`, `internal_ean13(ItemId)` = `2` + 11-digit id + check, `classify(&str) -> EAN13/UPC/CODE128` | `f04_fr_004_internal_ean13_valid_check_digit`, `f04_ac_005_barcode_normalised_for_uniqueness` |
| `fifo.rs` | `Layer`, `allocate(layers, qty, last_cost) -> Allocation { consumptions, unfunded_qty, cost_e4 }`, `settle_unfunded(unfunded, inbound) -> Settlement { correction }` (rust_decimal; rounded to cents at the end) | `f05_ac_001_sell_7_from_5at100_5at120_costs_740`, `f05_ac_002_unfunded_then_receive_posts_10_correction`, `f05_br_003_fifo_consumes_oldest_layer_first`, proptests `f05_br_001_prop_qty_conserved`, `f05_fr_011_prop_value_conserved` (1,000 random op sequences) |
| `auth.rs` | `SecretPolicy` (F01-BR-002), `LockoutPolicy` (5 tries / 5 min, SEC-003), `PermissionSet` union (F01-BR-004), `last_owner_guard` (F01-BR-003), `idle_timeout(role)` | `f01_br_002_pin_4_to_6_digits_not_user_code`, `f01_ac_003_locked_after_5_failures_for_5_minutes`, `f01_br_004_permissions_union`, `f01_br_003_last_active_owner_cannot_be_removed` |
| `item_rules.rs` | `suggest_code(type_letter, cat_short, model_short, next_seq)` (F04-FR-002), price checks F04-BR-002/004 | `f04_fr_002_code_suggestion_mcco_di135_04`, `f04_br_002_min_price_not_above_selling` |
| `party_rules.rs` | `customer_code(first_letter, seq)` (F10-FR-001) | `f10_fr_001_customer_code_letter_plus_4_digits` |
| `settings.rs` | `SettingKey` enum + catalogue (type, default, validation, `owner_only`) for every F02 §4 key | `f02_fr_003_every_setting_has_default_and_validates`, `f02_ac_003_price_code_key_is_owner_only` |

### 4.2 `sl-app` (services and ports; sync, no async runtime)
**Ports** (`ports.rs`): `Clock` (`now`, `business_date` with day cut-off), `IdGen`, `SecretHasher` (Argon2id lives in infra), `Store` with `fn read<T>(&self, f: impl FnOnce(&dyn ReadTx) -> AppResult<T>)` and `fn write<T>(&self, f: impl FnOnce(&mut dyn WriteTx) -> AppResult<T>)` (`BEGIN IMMEDIATE`, commit on `Ok`). `WriteTx` hands out repositories bound to the transaction (`users()`, `roles()`, `sessions()`, `approvals()`, `company()`, `settings()`, `series()`, `refdata()`, `items()`, `customers()`, `suppliers()`, `mechanics()`, `stock()`, `labels()`, `print_log()`, `audit()`, `idempotency()`). `AuditSink` is `WriteTx::audit()`, so audit rows commit with the action (SEC-008). `PrinterSink` (`send(profile, bytes)`) and `Renderer` (`render(view, template) -> RenderedDoc`) are implemented in `sl-infra-print`. `SessionStore` (in memory, token → `Actor`, idle tracking).
**Context:** each service method takes `&Ctx { token, client }`. `authorize(ctx, Permission)` resolves the `Actor { user_id, roles, permissions }`, touches `last_seen_at`, and returns `AUTH_REQUIRED` / `FORBIDDEN`. Every method calls it first (SEC-006). Method names equal command names, so `App::items_search(&self, ctx, req)` is what the adapter macro calls.

| Service | Commands | Notes |
|---|---|---|
| `AuthService` | `app_status`, `auth_setup_owner`, `auth_login`, `auth_logout`, `auth_session`, `auth_approve`, `auth_change_secret`, `auth_recover_owner` | `app_status` → `{ setup_required, app_version, schema_version }` (F01-AC-001). Approval returns a single-use token, 2 min (F01-FR-007); `Approvals::consume(token, action)` is used by later posting services |
| `UsersService`, `RolesService` | `users_list/get/create/update/deactivate/unlock/reset_secret`, `roles_list/get/create/update`, `permissions_catalogue` | `LAST_OWNER` guard; audit with field diffs |
| `CompanyService`, `SettingsService`, `NumberSeriesService`, `PrinterService` | `company_get/update`, `settings_get_all`, `settings_update`, `number_series_list/update`, `printer_profiles_list/create/update`, `document_printer_map_get/update` | `settings_get_all` strips owner-only keys for non-owners (F02-AC-003). `NumberSeries::allocate(code)` lives in `WriteTx` for later postings |
| `RefDataService` | `refdata_list/create/update/deactivate/merge/usage` | `kind` enum; merge moves references in one transaction (F03-FR-004); duplicate warning (F03-FR-005) |
| `ItemService` | `items_search`, `items_get`, `items_create`, `items_update`, `items_deactivate`, `items_card`, `items_generate_barcode`, `items_suggest_code` | Price fields need `items.edit_price`; changes write `item_price_history`; `last_cost` edit needs an Owner approval token (F04-BR-003); cost fields removed from responses without `items.view_cost` (SEC-009, F04-AC-004) |
| `CustomerService`, `SupplierService`, `MechanicService` | `customers_search/get/create/update/card`, `suppliers_search/get/create/update/card`, `mechanics_search/get/create/update/deactivate/card` | Cards return master data now; balances and open items are `0`/`[]` until M5 (documented in the DTO) |
| `StockQueryService` | `stock_on_hand(item_ids)` | Reads `stock_balances`; missing row = 0 |
| `PrintService`, `LabelService` | `print_preview(doc_type, source, template_id?)`, `labels_job_from_items`, `labels_preview`, `labels_print`, `labels_reprint`, `label_templates_list/update`, `labels_decode` | `source` = `Sample` (fixture view) until documents exist. `labels_print` advances `label_sheet_state` (F14-AC-003) and writes `print_log` |
| `AuditService` | `audit_search`, `audit_verify_chain` | Owner only |
| `SeedService` | used by `sl-cli seed` only (not a command) | §5 |

**Idempotency:** `items_create`, `customers_create`, `suppliers_create`, `mechanics_create`, `users_create`, `labels_print` take `client_request_id`. `WriteTx::idempotency().get_or_record(id, command, user, || …)` returns the first stored response (rule 9).
**Warnings:** `items_create`/`items_update`, `customers_create` and `suppliers_create` return `warnings` (duplicate part no. + make, duplicate mobile) and accept `acknowledged_warnings: Vec<String>` (rule 8 pattern).

### 4.3 `sl-contract`
- Modules per area (`auth`, `admin`, `refdata`, `items`, `parties`, `stock`, `print`, `labels`, `audit`, `common`, `error`, `permissions`, `commands`). Every DTO: `#[derive(Serialize, Deserialize, TS)]`, `#[serde(rename_all = "snake_case", deny_unknown_fields)]` on requests, `#[ts(export)]`. Money, qty, bp and ids are `i64`/`i32` with `#[ts(type = "number")]`. Optional request fields use `#[serde(default, skip_serializing_if = "Option::is_none")] #[ts(optional)]` so the TS shape matches the prototype's `field?: T`. Nullable response fields are `T | null`. Enums are SCREAMING_SNAKE string unions.
- Request and response shapes **mirror the prototype's hand-written contract** (`ui/src/lib/api/contract/*.ts`, PA-15). Deliberate differences go in `fixtures/contract-delta.md` (for example, `Item` gains `make_id`/`category_id` next to the display names, and `RefData` lists become `{ id, name, … }`).
- `ApiError { code: ErrorCode, message: String, details: Option<serde_json::Value>, error_id: Option<String> }`. `ErrorCode` = `VALIDATION`, `FORBIDDEN`, `NOT_FOUND`, `CONFLICT`, `AUTH_INVALID`, `AUTH_LOCKED`, `AUTH_REQUIRED`, `SETUP_REQUIRED`, `LAST_OWNER`, `PERIOD_CLOSED`, `APPROVAL_REQUIRED`, `INTERNAL`. `FieldError { field, line_no?, code, message }`. `Warning { code, key, message, details }`.
- `permissions.rs`: `pub const SALES_INVOICE_CREATE: &str = "sales.invoice.create"` … for every row of users-and-roles §2, plus `PERMISSIONS: &[PermissionInfo { name, group, description_key }]`.
- `commands.rs`: one macro invocation is the single source of truth:
  `commands! { (app_status, AppStatusRequest, AppStatus, Public), (auth_login, LoginRequest, LoginResponse, Public), (items_search, ItemsSearchRequest, ItemsSearchResponse, Session), … }`. It expands to `COMMANDS: &[CommandInfo]` and to a callback macro `for_each_command!($m)`, which adapters use to generate routes or handlers (tech-stack §3.4).

### 4.4 `sl-infra-sqlite`
`db.rs` (open, pragmas, writer mutex, reader pool) · `bootstrap.rs` (§3.2) · `migrations.rs` + `migrations/` · `tx.rs` (`SqliteStore` implements `Store`; `SqliteWriteTx` wraps `rusqlite::Transaction` with `TransactionBehavior::Immediate`) · `repo/{users,roles,sessions,approvals,company,settings,series,refdata,items,parties,stock,labels,print_log,audit,idempotency}.rs` · `fts.rs` (row build, query builder: each word → `"word"*`, AND; code-prefix branch on `items.code` using a range scan; exact barcode via `item_barcodes`; merge + rank, limit 50) · `audit.rs` (hash chain: `hash = SHA-256(prev_hash ‖ canonical JSON of the row without hash)`; verify walks the chain) · `integrity.rs` (IC-1, IC-2, IC-8 now; IC-3…IC-7 added with their tables) · `secret.rs` (Argon2id `SecretHasher`; it lives here because the app layer must stay pure, see check-deps).

### 4.5 `sl-infra-print`
| Module | Content |
|---|---|
| `escp.rs` | ESC/P byte writer: init `ESC @`, condensed `SI`/`DC2`, double-width `ESC W n`, bold, line spacing `ESC 2`, form feed. Page model: `columns ∈ {80, 100, 136}`, `lines_per_page` |
| `escpos.rs` | ESC/POS writer: 42/48 chars, align, bold, `GS V` cut, `ESC p` drawer kick, native barcode `GS k` (EAN-13 / Code 128) |
| `text_layout.rs` | Fixed-width helpers: pad/truncate by display width, right-align money (`1,234.50`), wrap, columns |
| `templates/dm_invoice.rs` | F19-FR-004: 100 columns, 30 item lines per page, header from company profile, title, customer, number, cashier, date/time, columns code / description+make / qty / price / amount, "continued on next page" marker plus a repeated header on page 2+, totals on the last page, `COPY n` marker (F19-FR-008) |
| `templates/thermal_receipt.rs` | F19-FR-005 (logo omitted until S2), Code 128 of the invoice no. |
| `labels/dm_tag_sheet.rs` | F14-FR-003 tag sheet: **5 tags across, 4 text lines per tag**, line 1 item code, line 2 `<coded selling>/<coded cost>`, line 3 vehicle model + supplier short name, line 4 shop name + bin location; no barcode (F14-BR-003). Geometry from `layout_json`: `{ printer_columns: 136, condensed: true, tags_across: 5, tag_width: 27, gutter: 0, lines_per_tag: 4, row_pitch_lines: 6, top_margin_lines: 0, positions_per_sheet: N }`. Start position F14-FR-004 skips blank tags |
| `labels/sheet.rs` | A4 sheet: rows, columns, margins, label size, field list, barcode on/off; output **SVG pages** until spike S3 picks the PDF engine |
| `labels/thermal.rs` | One label per row, ESC/POS text + native barcode |
| `barcode.rs` | `barcoders` EAN-13 / Code 128 → SVG (A4) and module arrays; internal EAN generated by `sl-domain::barcode` |
| `sink.rs` | `FileSink` (all platforms: writes `.prn`/`.svg` into `target/dev-data/print-out/`), `WindowsRawSink` (`#[cfg(windows)]`, spooler `RAW`, after spike S2) |

**Golden tests** (`insta`, snapshots in `crates/sl-infra-print/tests/snapshots/`, escape bytes rendered as `<ESC>@` tokens so snapshots stay readable): `f19_ac_001_35_line_invoice_two_pages_continued`, `f19_fr_004_invoice_header_from_company_profile`, `f19_fr_008_reprint_marked_copy`, `f14_ac_001_tag_line2_reads_rba_hab`, `f14_ac_002_tag_price_607_prints_rba`, `f14_fr_003_tag_sheet_5_across_4_lines_no_barcode`, `f14_fr_004_start_position_13_skips_12_tags`, `f14_fr_003_thermal_label_has_code128`, `f14_fr_003_a4_sheet_3x8_layout`, `f19_fr_005_thermal_receipt_48_cols`. Every snapshot change needs explicit review (`cargo insta review`); CI runs with `INSTA_UPDATE=no`.

### 4.6 Adapters and binaries
- **`sl-adapter-http`** (axum): `router(app: Arc<App>, cfg) -> Router`. Routes come from `for_each_command!`: `POST /api/<command>` with a JSON body. Each handler calls `tokio::task::spawn_blocking(move || app.<cmd>(&ctx, req))` because services are sync. `GET /api/health` and `GET /api/version`. Token: `Authorization: Bearer <base64url>`; `Public` commands skip it. Body limit 1 MB; `catch_unwind` → `INTERNAL` with `error_id` (logged). Error → status: `VALIDATION` 422, `FORBIDDEN`/`APPROVAL_REQUIRED` 403, `NOT_FOUND` 404, `CONFLICT`/`LAST_OWNER`/`PERIOD_CLOSED` 409, `AUTH_INVALID`/`AUTH_REQUIRED` 401, `AUTH_LOCKED` 423, `SETUP_REQUIRED` 428, `INTERNAL` 500. The body is always `ApiError`. CORS is off by default; `--dev` allows only `http://localhost:5173` (methods `POST`, headers `authorization, content-type`). The Vite dev server also proxies `/api` → `127.0.0.1:8787`, so CORS is a fallback.
- **`sl-server`**: `clap` args `--data-dir` (default `target/dev-data` in debug, `%ProgramData%\Storeline` in release), `--bind 127.0.0.1:8787` (LAN bind and TLS come later, SEC-012), `--dev`. Wires `SqliteStore` + `Argon2Hasher` + `SystemClock` + `FileSink`/`WindowsRawSink` + `tracing-appender` daily logs. Feature **`embed-ui`** (on in release builds): `rust-embed` serves `ui/dist` at `/` with SPA fallback to `index.html`, and `/api/*` is routed first. One binary serves the UI and the API.
- **`sl-adapter-tauri`**: placeholder crate. A `lib.rs` doc comment plus a compile-time test that `for_each_command!` expands into a list of handler names. No `tauri` dependency yet, so CI stays fast. The real `#[tauri::command]` generation comes in slice 8.
- **`sl-cli`** (`clap` + `anyhow`): `seed --db <file> --fixture <json> [--profile base|demo] [--dry-run]`, `backup --db <file> --out <dir>`, `check --db <file>` (IC checks + `audit_verify_chain` + `integrity_check`), `migrate --db <file> [--status]`, `fts-rebuild --db <file>`. `import` (F22) is reserved.

## 5. Master data seed pipeline

**Export (UI side, deterministic):** `ui/scripts/export-seed.ts`, run with `pnpm -C ui seed:export` (adds dev dependency `tsx`), imports the existing builders (`buildRefData`, `buildItems`, `buildCustomers`, `buildSuppliers`, `buildMechanics`, company seed). It writes `fixtures/seed/storeline-seed.v1.json`. The data is already fictional ("All names are fictional"), uses `555` phone numbers, and comes from no legacy file. The exporter still asserts that no phone outside the `0xx 555 xxxx` pattern and no NIC is present.
**Shape** (references by business key, never by mock id):
```json
{ "format": "storeline-seed", "version": 1, "generated_from": "ui mock seed @ <git sha>",
  "company": {…}, "categories": [{ "short_code": "BRK", "name": "BRAKES", "default_margin_bp": 3800 }],
  "makes": ["BAJAJ GENUINE", …], "vehicle_brands": ["Bajaj", …],
  "vehicle_models": [{ "brand": "Bajaj", "name": "DISCOVER 125", "short_code": "DI125", "vehicle_type": "M" }],
  "countries": [...], "units": [{ "code": "PCS", "name": "Pieces", "allows_decimal": false }],
  "suppliers": [{ "code": "S001", "short_name": "…", … }], "customers": [{ "code": "L0001", "group": "MECHANIC", "credit_limit": 5000000, … }],
  "mechanics": [{ "code": "A-01", "commission_rate_bp": 500, … }],
  "items": [{ "code": "MBRK PU150 02", "category": "BRK", "make": "BAJAJ GENUINE", "unit": "PCS", "selling_price": 145000,
              "last_cost": 120000, "barcodes": ["479…"], "fitments": [{ "brand": "Bajaj", "model": "PULSAR 150" }],
              "equivalents": ["…"], "preferred_supplier": "S003", "is_active": true, … }],
  "demo_users": [{ "code": "CASH1", "role": "CASHIER", "pin": "1111" }] }
```
Volumes: 16 categories, 16 makes, 4 vehicle brands, 13 models, 8 banks (merged with the migration seed by code), 7 units (mock `Nos`→`PCS`, `m`→`M`, `Hr`→`HR`), 120 items, 25 customers, 15 suppliers, 8 mechanics. A JSON schema (`fixtures/seed/schema.json`) and a Rust `serde` model (`sl-app::seed::SeedFile`, `deny_unknown_fields`) both validate the file. `cargo xtask seed-export --check` regenerates the file and diffs it, so a mock change cannot silently drift from the fixture.
**Import (`sl-cli seed`, `SeedService::apply`):** one write transaction. (1) Refuse if any posted document exists. (2) Validate the whole file first and report every problem. (3) Upsert by business key in dependency order: refdata → suppliers → customers → mechanics (mechanics with `commission_rate_bp > 0` get a FLAT `commission_schemes` row per distinct rate) → items → barcodes → fitments → equivalents. (4) Write `item_price_history` with source `IMPORT`. (5) `fts_rebuild`. (6) Record `import_runs` (mode `SEED`, file SHA-256, counts) and one audit row. (7) Commit and print a reconciliation table (`file count / inserted / updated / unchanged / rejected`). A second run reports all rows `unchanged` (idempotent). Upsert compares fields and bumps `row_version` only on a real change. `--profile demo` also creates `demo_users` with the given PINs. This needs `--allow-demo-users`, and the release `sl-server` never runs the seed itself.
**Out of scope:** opening stock and FIFO layers. D5 says opening stock comes from a physical count, and posting it needs `Inventory::receive` (M3). The M3 slice adds `sl-cli seed --opening-count`, which goes through the real stock-count service and never through direct SQL. Customer and supplier opening balances wait for F10/F12 open items (M5). Users other than demo users: the Owner is created by the first-run screen. Settings stay at catalogue defaults.

## 6. The three prototype feedback comments

### 6.1 GRN entry — "add new item" (quick-add from the GRN item lookup)
- Spec basis: F13-FR-002 ("unknown item → quick-create dialog"), F04-FR-001/002/015, F03-FR-006.
- Backend (slice 4): `items_create` accepts `ItemsCreateRequest { client_request_id, code: Option (empty → server applies items_suggest_code), description, category_id, make_id?, unit, part_no?, barcode?, is_stock (default true), bin_location?, fitments?, selling_price? , acknowledged_warnings }` and returns `{ item: Item, warnings }`. Permission `items.edit`. A Storekeeper has no `items.edit_price`, so for them `selling_price` must be absent or 0. The price is then set by the GRN line's "update selling price" when the GRN posts (F13-FR-005). The duplicate part no. + make or an existing barcode returns a warning or an error (F04-FR-015, F04-AC-005). The new item is in `items_fts` before commit, so the next search finds it. Refdata quick-add (`refdata_create` for make or category) is available from the same dialog.
- UI follow-up (svelte-ui-engineer, after slice 6): in the GRN line item lookup, "no match" shows `Ins — New item`. `QuickItemDialog` pre-fills a scanned barcode or the typed part no., shows `items_suggest_code`, saves with `F5`, then fills the GRN line and moves the focus to Qty. Playwright flow `grn_quick_add_item_keyboard`.
- Spec change (edit-spec): add **F13-AC-007** "An unknown code typed on a GRN line → quick-create (code, description, category, unit) → the line uses the new item and search finds it."

### 6.2 GRN entry — "price tag print limited" (richer tag and sticker printing)
- Spec basis: F14-FR-001…008, F19-FR-001. The prototype only prints labels from a GRN with a fixed template. The backend plan covers the full F14 set:
  - Job sources: `labels_job_from_items` (now), `labels_job_from_grn` (M3, uses `label_qty`), from a stock count and from the price-change report (M3).
  - Three built-in templates (migration 0011) with editable `layout_json`: the **dot-matrix tag sheet** (5 across × 4 lines, coded prices, no barcode), an **A4 sticker sheet** (rows × columns, margins, field list, EAN-13/Code 128) and a **thermal 80 mm** label (barcode). The owner can copy a built-in and change the fields shown on each line, the tag width, the pitch and the positions per sheet (template editor, F14 §5).
  - Partly used sheets: `label_sheet_state` + start position (F14-FR-004, F14-AC-003). Preview returns rendered text or SVG plus a position map. Reprint any job.
  - Automatic internal barcode for barcode templates (F14-FR-007). `labels_decode` for Owner/Manager (F14-FR-008).
- **Matching the old dot-matrix capability:** before slice 5, the `legacy-analyst` agent extracts the old tag/sticker print routine from `legacy/source`. Wanted: tag width, tags across, lines per tag, row pitch, condensed mode, and any extra variants (sticker roll, single-column). The geometry goes into the built-in template defaults and into an anonymised golden sample. The defaults in §4.5 apply if the source is unclear (owner question Q2).
- Supplier short name on line 3 needs `suppliers.short_name` (spec change to F12 §6; default = first 8 characters of the code).

### 6.3 POS invoice — "cash transfer to credit account" (putting a sale on the customer's account)
- Spec basis: F06-FR-022/023/024, F06-BR-004, F06-AC-002/003/006. The data shape is already in place: tender `ON_ACCOUNT` (`sales_tenders`, migration 0009).
- **Tender semantics (backend, M4 `sales_invoice_validate/post`, schema now):** (1) At most one `ON_ACCOUNT` tender. Its amount is **computed by the server** = `net_total − Σ(CASH + CHEQUE + CARD)` when that is positive; a client-sent amount must match it or the request returns `VALIDATION`. (2) `ON_ACCOUNT > 0` ⇒ `customer_id` is required (`VALIDATION`, field `customer_id`, message "Select an account customer for the balance", F06-AC-003) and the invoice is a credit sale (copies `sales.copies_credit`). (3) Change is given only from CASH: `change_given = max(0, Σ tenders − net_total)`, and it must be ≤ the CASH amount. (4) Credit-limit, overdue and on-hold checks return warnings (`CREDIT_LIMIT_WARNING`, …) per `credit.limit_policy` (D7: warn only). (5) Posting creates the receivables open item and ledger entry (F10) and debits Accounts receivable (F06 §7).
- UI follow-up (payment dialog): a clearly labelled action **"Balance to account"** on `F7` (free in ui-guidelines §2; `Alt+4` stays). It puts the remaining balance on account in one key press. With no account customer selected, it opens customer search (`F4`) or quick-create (F06-FR-021) inside the dialog. It then shows the customer's balance, credit limit and available credit, plus any credit warnings with `Ctrl+Enter` to acknowledge. Add `F7` to ui-guidelines §2 with edit-spec.
- The phrase could also mean something else; see owner question Q1.

## 7. External interface and transport
- One contract, `sl-contract`, serves both adapters. Services never import `axum` or `tauri` (check-deps).
- UI (slice 6 follow-up): add `HttpTransport` (`fetch('/api/' + cmd)`, bearer token, `ApiFault` from the error body) in `ui/src/lib/api/`. `runtime.ts` chooses the transport from `import.meta.env.VITE_TRANSPORT` (`mock` | `http` | later `tauri`). The Firebase prototype build keeps `mock`. `pnpm -C ui dev` with `VITE_TRANSPORT=http` uses the Vite proxy.
- `cargo xtask codegen` runs the `ts-rs` export (`cargo test -p sl-contract --features export`, `TS_RS_EXPORT_DIR=ui/src/lib/api/generated`). It then writes `generated/commands.ts` (command union + `Public`/`Session` map) and `generated/client.ts` (`api.items.search(req)`) from `COMMANDS`, and runs Prettier on the output. `--check` fails on any diff. The hand-written `ui/src/lib/api/contract/` is retired area by area, as soon as the generated types cover that area and `svelte-check` passes.
- There is no OpenAPI. The generated client plus `COMMANDS` is the interface description, and `GET /api/version` returns `{ app_version, schema_version, contract_hash }`.

## 8. CI and release

**`.github/workflows/ci.yml`** (on `pull_request` and `push` to `main`; also `workflow_call`). `concurrency: ci-${{ github.ref }}`, cancel-in-progress for PRs. Permissions `contents: read`. Third-party actions pinned by commit SHA.
| Job | Runner | Steps |
|---|---|---|
| `rust` (matrix) | `ubuntu-latest`, `windows-latest` | checkout → `rustup show` (installs the toolchain from `rust-toolchain.toml`) → `Swatinem/rust-cache` (key includes `Cargo.lock` + OS) → `taiki-e/install-action` (`cargo-nextest`, `cargo-deny`, `cargo-insta`) → `cargo fmt --all --check` → `cargo clippy --workspace --all-targets --locked -- -D warnings` → `cargo xtask check-deps` → `cargo deny check` (Linux only) → `cargo nextest run --workspace --locked --profile ci` (JUnit output) → `cargo xtask codegen --check` → `cargo xtask seed-export --check` (Linux only) |
| `ui` | `ubuntu-latest` | `pnpm/action-setup` (version from `packageManager`) → `actions/setup-node` (LTS, `cache: pnpm`) → `pnpm -C ui install --frozen-lockfile` → `lint` → `check` → `test` → `build` (includes the bundle budget) |
| `perf` | `ubuntu-latest` | `cargo nextest run -p sl-infra-sqlite --release -E 'test(nfr_per_001)'`: 20,000 synthetic items derived from the 120-item seed. CI gate p95 ≤ 250 ms; the 100 ms target is measured on the reference PC (spike S1) |

`cargo xtask ci` runs the same steps locally, in the same order (tech-stack §9).

**`.github/workflows/release.yml`** (on `push` to `main` and on tags `v*.*.*`). Runs `uses: ./.github/workflows/ci.yml` first; release jobs `needs: ci`. Permissions `contents: write` on the publish job only.
| Job | Runner | Output |
|---|---|---|
| `build` (matrix) | `windows-latest` → `x86_64-pc-windows-msvc`; `ubuntu-latest` → `x86_64-unknown-linux-gnu` | `pnpm -C ui build` with `VITE_TRANSPORT=http` → `cargo build --release --locked -p sl-server --features embed-ui -p sl-cli` → package `storeline-<ver>-<target>.zip` (Windows) / `.tar.gz` (Linux) containing `sl-server[.exe]`, `sl-cli[.exe]`, `README-run.txt`, `LICENSE` → upload artifact |
| `publish` | `ubuntu-latest` | Download artifacts, `sha256sum > SHA256SUMS`, `gh release create` |
| `tauri` (later, slice 8+) | `windows-latest` | `cargo tauri build` → NSIS installer (tech-stack §4). Not in this phase |

**Versioning:** the single source is `[workspace.package] version` (SemVer, start `0.1.0`). A push to `main` publishes a **pre-release** tagged `v<version>-main.<run_number>`. A manual tag `v<version>` (after bumping `Cargo.toml` in a PR) publishes a full release. `sl-server --version` prints `<version>+<git short sha>` (set by `build.rs` from `GITHUB_SHA` or `git rev-parse`). Pre-releases older than the last 10 are deleted by the publish job.
**Branch rules** (GitHub settings, documented in `CONTRIBUTING.md`): `main` protected; PR required; required checks `rust (ubuntu-latest)`, `rust (windows-latest)` and `ui`; squash merge only; linear history; no force push; branch names `slice/<n>-<topic>`, `feat/Fnn-<topic>`, `fix/<topic>`.

## 9. Build slices (overnight order)

Each slice ends with `cargo xtask ci` green, a commit per logical step, and the spec changes it needs (§11).

**Slice 1 — Workspace + domain value types.** Files: root `Cargo.toml`, `rust-toolchain.toml`, `deny.toml`, `.cargo/config.toml`, every crate's `Cargo.toml` + `lib.rs` stub, `crates/sl-domain/src/{money,qty,pct,date,ids,code,numbering,pricing,line_math,price_code,barcode,fifo,auth,item_rules,party_rules,settings}.rs`, `xtask/src/{main,check_deps,ci}.rs` (ci = fmt, clippy, check-deps, nextest). Tests: every §4.1 test, with proptest sequences for FIFO and rounding; `xtask check_deps` unit test on a fake metadata graph. Verify: `cargo xtask ci`; `cargo nextest run -p sl-domain`; `cargo llvm-cov -p sl-domain --fail-under-lines 80` (NFR-MNT-002).

**Slice 2 — Migrations, DB, seed importer, `sl-cli seed`.** Files: `sl-infra-sqlite/src/{db,bootstrap,migrations,tx,fts}.rs`, `migrations/0001…0012_*.sql`, `migrations/CHECKSUMS`, `sl-infra-backup/src/{online,manifest}.rs`, `sl-app/src/seed.rs`, `sl-cli/src/{main,seed,migrate,backup,check}.rs`, `ui/scripts/export-seed.ts`, `fixtures/seed/{storeline-seed.v1.json,schema.json,README.md}`, `xtask/src/seed_export.rs`, `sl-testkit/src/{db,fixtures,integrity}.rs`. Tests: `migrations_are_append_only`, `migrations_apply_on_empty_db`, `schema_matches_spec_columns`, `nfr_rel_006_failed_migration_restores_backup`, `f21_ac_002_update_audit_log_aborts`, `f05_fr_005_update_stock_movement_aborts`, `f22_fr_002_seed_rerun_is_idempotent`, `seed_counts_match_fixture` (120/25/15/8), `seed_refuses_db_with_posted_documents`, `f04_ac_001_fts_clutch_di135_finds_item` (seed data). Verify: `pnpm -C ui seed:export && cargo xtask seed-export --check`; `cargo run -p sl-cli -- seed --db target/dev-data/shop.db --fixture fixtures/seed/storeline-seed.v1.json` twice (second run: all unchanged); `cargo run -p sl-cli -- check --db target/dev-data/shop.db`.

**Slice 3 — Auth, roles, sessions, company, settings, refdata + contracts.** Files: `sl-contract/src/{common,error,permissions,commands,auth,admin,refdata}.rs`, `sl-app/src/{ctx,ports,auth,users,roles,company,settings,number_series,printers,refdata,audit}.rs`, `sl-infra-sqlite/src/{secret,audit}.rs` + `repo/{users,roles,sessions,approvals,company,settings,series,refdata,audit,idempotency}.rs`, `xtask/src/codegen.rs` (real `ts-rs` export). Tests (service level, `sl-testkit` in-memory DB + fake clock): `f01_ac_001_empty_db_reports_setup_required`, `f01_ac_002_cashier_settings_forbidden`, `f01_ac_003_lockout_5_minutes`, `f01_ac_005_secrets_stored_as_argon2id`, `f01_fr_007_approval_token_single_use_2_minutes`, `f01_fr_010_recovery_issues_new_code`, `f01_br_003_last_owner_guard`, `f02_ac_002_series_below_last_used_refused`, `f02_ac_003_cashier_cannot_read_price_code_key`, `f02_fr_006_settings_change_audited_old_new`, `f03_ac_001_rename_category_shows_on_items`, `f03_ac_002_make_in_use_not_deleted`, `f03_ac_003_merge_moves_items`, `f21_fr_003_audit_chain_verifies_and_detects_tamper`, `sec_005_idle_timeout_ends_session`. Verify: `cargo xtask codegen && git diff --exit-code ui/src/lib/api/generated`; `pnpm -C ui check`.

**Slice 4 — Items, mechanics, customers, suppliers, stock on hand.** Files: `sl-contract/src/{items,parties,stock}.rs`, `sl-app/src/{items,customers,suppliers,mechanics,stock_query}.rs`, `sl-infra-sqlite/src/repo/{items,parties,stock}.rs`, FTS query builder. Tests: `f04_ac_001_search_clutch_di135`, `nfr_per_001_search_20k_items_p95` (perf job), `f04_ac_002_exact_barcode_returns_single_item`, `f04_ac_003_all_models_fitment_matches_any_brand_model`, `f04_ac_004_cashier_card_hides_cost_and_margin`, `f04_ac_005_duplicate_barcode_refused`, `f04_fr_007_price_change_writes_history_and_needs_permission`, `f04_br_003_last_cost_edit_needs_owner_approval`, `f04_fr_014_deactivated_item_hidden_from_search_default`, `f13_ac_007_quick_add_item_found_by_search` (§6.1), `f10_fr_001_customer_code_auto`, `f15_fr_001_mechanic_crud`, `rule9_items_create_repeated_request_returns_first_result`, `rule8_duplicate_part_make_warns_then_acknowledged`, `f21_ac_001_price_change_audit_diff`. Verify: `cargo nextest run -p sl-app -p sl-infra-sqlite`; `cargo xtask codegen --check`.

**Slice 5 — Printing: dot-matrix invoice, tag/sticker labels, price code, barcodes, goldens.** Prerequisite: legacy-analyst note on tag geometry (§6.2). Files: `sl-infra-print/src/{escp,escpos,text_layout,barcode,sink}.rs`, `templates/{dm_invoice,thermal_receipt}.rs`, `labels/{dm_tag_sheet,sheet,thermal}.rs`, `sl-app/src/{print,labels}.rs` (document views `InvoiceView`, `LabelView` + sample-view builders from the seed), `sl-contract/src/{print,labels}.rs`, `sl-infra-sqlite/src/repo/{labels,print_log}.rs`. Tests: every §4.5 golden + `f14_ac_003_next_job_starts_at_13`, `f14_ac_004_cashier_cannot_decode`, `f14_fr_007_barcode_template_generates_internal_ean`, `f19_fr_009_print_logged`, `f02_ac_001_phone_change_shows_on_next_preview`. Verify: `cargo nextest run -p sl-infra-print`; `cargo insta test --check`; manual: `sl-cli` sample print to `target/dev-data/print-out/` and a visual check of the `.prn` with `cat -v`.

**Slice 6 — HTTP adapter, `sl-server`, serve UI.** Files: `sl-adapter-http/src/{lib,routes,error,auth}.rs`, `sl-server/src/{main,config,wiring,embed}.rs`, `sl-adapter-tauri/src/lib.rs` (placeholder), `ui/src/lib/api/{HttpTransport.ts,runtime.ts}`, `ui/vite.config.ts` (proxy `/api`). Tests: `http_every_command_has_a_route` (from `COMMANDS`), `http_error_codes_map_to_status`, `http_session_required_for_session_commands`, `http_panic_returns_internal_with_error_id`, `http_cors_only_in_dev`, `embed_ui_serves_index_and_spa_fallback` (feature-gated); UI `HttpTransport.test.ts` with mocked `fetch`; Playwright smoke `e2e/http-login.spec.ts` (first run → owner setup → login → item search) against `sl-server --dev` + Vite. Verify: `cargo run -p sl-server -- --dev` + `VITE_TRANSPORT=http pnpm -C ui dev`, then do the smoke flow by hand; `pnpm -C ui build && cargo run -p sl-server --features embed-ui` and open `http://127.0.0.1:8787`.

**Slice 7 — `xtask ci` complete, GitHub workflows, release artifacts.** Files: `xtask/src/{ci,release}.rs` (full §8 order; `release` builds UI + server + cli and packages them locally), `.github/workflows/{ci,release}.yml`, `.config/nextest.toml` (`ci` profile: retries 0, JUnit), `CONTRIBUTING.md` (branch rules), update `dev-environment.md` §2 commands. Verify: `cargo xtask ci` on Linux and Windows; open a PR and see both matrix legs + `ui` green; merge and see the `v0.1.0-main.N` pre-release with 2 archives + `SHA256SUMS`; download the Windows zip, run `sl-server.exe`, and reach the login screen.

## 10. TDD approach
- For each slice: write the spec-id tests first from the AC/BR text (red), implement until green, then refactor. A business rule has no code without a named test. Test names follow `fnn_br_nnn_…`, `fnn_ac_nnn_…`, `nfr_xxx_nnn_…`, `sec_nnn_…`, `dcN_…` (data-conventions section), `ruleN_…` (CLAUDE.md rule).
- Property tests (`proptest`, 256 cases locally, 1,024 with `PROPTEST_CASES` in CI): FIFO (qty and value conservation, oldest-first order, unfunded settlement), retail rounding (bands, idempotence, monotonicity), money × qty rounding against an i128 reference, invoice discount spread, price code roundtrip.
- Service tests run on in-memory SQLite with **real migrations**. They check rollback (inject a failing repository call through `sl-testkit::FailAfter(n)` and assert that nothing changed). Every test that writes stock runs `sl-testkit::assert_integrity(&db)` (IC-1, IC-2, IC-8 now; more checks as they are added).
- Golden prints use `insta`; a snapshot is accepted only after a human review.
- Coverage: `cargo llvm-cov` reports in CI; the domain crate is gated at 80 % lines (NFR-MNT-002).

## 11. Spec and doc changes to make with the slices (edit-spec)
| Slice | Change |
|---|---|
| 2 | data-model-overview §1: add `approvals`, `idempotency_keys`, `grn_drafts`; F01 §6: reserved `SYSTEM` user, `approvals` columns, `roles.allow_pin_login/idle_minutes/backdate_days`; F03 §7: `categories.short_code`, `vehicle_models.short_code`, `vehicle_models.vehicle_type`, `name_key`, seeded unit codes incl. `HR`; F02 §6: `settings` stores overrides, defaults in the catalogue; F05 §7: `unit_cost_e4` on consumptions |
| 3 | architecture §4: error codes `AUTH_REQUIRED`, `SETUP_REQUIRED`, `INTERNAL`, `error_id`; users-and-roles §2: `◐` split into `customers.create`, `reports.sales.own_day` |
| 4 | F12 §6: `suppliers.short_name`; F13 §9: new F13-AC-007 (§6.1) |
| 5 | F14 §6: `layout_json` keys for the tag sheet; `label_jobs.printer_profile_id/status` |
| 6 | tech-stack §10: S4 result; dev-environment §2: `VITE_TRANSPORT`, default port 8787 |
| 7 | tech-stack §9: release workflow and versioning; roadmap: note that the M0 Tauri demo moved to slice 8 |
| M4 | ui-guidelines §2 and F06 §5: `F7` "Balance to account" in the payment dialog (§6.3) |

## 12. Decisions and risks (recommended defaults; D1–D13 unchanged)
| # | Topic | Recommended default |
|---|---|---|
| D-1 | M0 exit says "one command over Tauri and HTTP" | HTTP first (slices 1–7); the Tauri adapter is a placeholder and becomes real in slice 8 before M0 is signed off |
| D-2 | Roadmap M2 includes F16 chart of accounts + posting engine | Separate slice after slice 7 (`0013_gl_core`); it must exist before any M3 posting |
| D-3 | FKs to tables owned by later milestones | Plain `INTEGER` now; FK added by table rebuild in the owning migration (§3.3). Safe because no shop DB exists before M6 |
| D-4 | Settings storage | Catalogue (type, default, validation) in `sl-domain::settings`; table holds overrides only |
| D-5 | `created_by` before any user exists | Reserved, non-login `SYSTEM` user (id 1); it never counts for F01-BR-003 |
| D-6 | Sessions | In-memory token map (tech-stack §7) + `sessions` row with `token_hash` for audit; a restart ends all sessions (`end_reason = RESTART`) |
| D-7 | Negative half-up rounding | Ties away from zero (−0.005 → −0.01), so a reversal mirrors the original exactly |
| D-8 | A4 label/PDF output before spike S3 | SVG pages for preview and goldens; PDF when S3 picks the engine |
| D-9 | Linux printing | `FileSink` only (dev and LAN server tests); raw printing is Windows-only (spike S2) |
| D-10 | Seed fixture | Dev/demo/training only; never used for go-live (F22 import is). Demo users need `--allow-demo-users` |
| D-11 | Release on every `main` merge | Pre-release `v<ver>-main.<n>`; full release only from a manual tag |
| R-1 | `ts-rs` output (`T | null` vs `T?`, enum unions) may differ from the hand-written prototype contract | Spike S4 in slice 3; differences logged in `fixtures/contract-delta.md`; UI switches area by area |
| R-2 | FTS5 prefix search speed on 20,000 items | `prefix` indexes + code range scan; perf job in CI; fall back to trigram tokenizer if p95 > 100 ms on the reference PC |
| R-3 | Windows CI time (bundled SQLite, argon2) | `rust-cache`, `opt-level` 2 for deps, `--locked`; nextest partitioning if > 15 min |
| R-4 | Tag geometry unknown | legacy-analyst extraction + owner sample (Q2) before goldens are approved |
| R-5 | Library APIs not checked at plan time | The implementer confirms `rusqlite_migration`, `ts-rs`, `rust-embed`, `barcoders` and `axum` usage against current docs in slice 1 |

## 13. Questions for the owner
| # | Question | Default if no answer |
|---|---|---|
| Q1 | "Cash transfer to credit account": does it mean (a) putting all or part of a sale on the customer's credit account from the payment dialog, (b) changing an already-posted cash invoice to a credit invoice, or (c) a customer paying cash into their credit account? | (a), as in §6.3. (b) is done by a same-day void and re-issue (posted invoices cannot change). (c) is the F10 receipt |
| Q2 | Tag stock: can you give a sample of the old dot-matrix tag sheet (tags across, tag size, sheets or continuous roll) and say what "limited" means (missing fields, sizes, sources)? | 5 across × 4 lines on 136-column condensed, 6-line pitch; jobs from items, GRN, count and price changes |
| Q3 | Quick-add from GRN by a Storekeeper: may they type a selling price, or is the price always set when the GRN posts (Manager)? | Price set by the GRN line on posting; quick-add sets price 0 |
| Q4 | Release builds on GitHub on every merge to `main` (pre-releases): OK to publish there? They contain no shop data | Yes, pre-releases; full releases only from a manual tag |
