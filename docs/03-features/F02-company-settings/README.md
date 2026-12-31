# F02 — Company Profile & System Settings

## 1. Purpose
Configure shop identity, document numbering, business policies and printers without code changes.

## 2. Actors
Owner (edit); all users read what they need.

## 3. Functional requirements

| ID | Requirement | Pri |
|---|---|---|
| F02-FR-001 | Company profile: business name, proprietor, address (3 lines), phone ×2, email, business registration no., tax registration no., tagline (e.g. "Dealers of Motorcycle & Three-Wheeler Parts"), logo, document footer (e.g. return policy). Used by every print template. | M |
| F02-FR-002 | Number series: prefix, next number, padding, yearly reset. The next number can only be set higher than the last one used. | M |
| F02-FR-003 | Settings screen grouped by module (catalogue §4). Each setting has a type, default, description and validation. | M |
| F02-FR-004 | Printer profiles and document → printer mapping (F19). | M |
| F02-FR-005 | Back-dating window per role (default 0 days for Cashier). | S |
| F02-FR-006 | Every settings change is recorded in the audit trail with old and new values. | M |
| F02-FR-007 | Export and import settings as JSON (reinstall). | C |
| F02-FR-010 | Feedback comments: a user can pin a comment to a place on a screen (`Ctrl` + right-click) and send it to the Storeline developers over the internet. Switched on or off in Settings, General tab; kept per device, not a catalogue setting, and **off by default** in the shipped app. Only the comment, its time, the user's code and name, the screen name and the position are sent (SEC-017). Without internet the comment waits on the device; nothing else depends on it. | C |

## 4. Settings catalogue (defaults)

| Key | Type | Default | Used by |
|---|---|---|---|
| `stock.negative_policy` | ALLOW / WARN / BLOCK | WARN | F05, F06 |
| `sales.price_floor` | NONE / LAST_COST / FIFO_COST | LAST_COST | F06 |
| `sales.max_invoice_discount_pct` | pct | 10 % (higher needs approval) | F06 |
| `sales.invoice_rounding` | NONE / RS1 / CENTS50 | NONE | F06 |
| `sales.copies_cash` / `sales.copies_credit` | int | 1 / 2 | F06, F19 |
| `sales.require_mechanic` | bool | false | F06 |
| `sales.merge_duplicate_lines` | bool | false | F06 |
| `sales.card_payments_enabled` | bool | true | F06, F10 |
| `pricing.group_discounts_enabled` | bool | **false** (mechanic / customer-group discounts off at launch) | F06, F10 |
| `pricing.retail_rounding` | NONE / NEAREST_5 | NEAREST_5 | F13 |
| `credit.limit_policy` | NONE / WARN / BLOCK | WARN | F06, F10 |
| `credit.default_days` | int | 30 | F10 |
| `payables.default_terms_days` | int | 30 | F12 |
| `ageing.buckets` | int[] | 30, 60, 90, 120 | F10, F12 |
| `returns.max_days` | int | 0 (unlimited) | F07 |
| `quotations.valid_days` | int | 7 | F08 |
| `commission.enabled` | bool | true | F15 |
| `labels.price_code_key` | 10 letters | `BTUSHARIDK` (Owner only) | F14 |
| `tax.enabled` | bool | false | F17 |
| `gl.fiscal_year_start_month` | 1–12 | 4 (April) | F16 |
| `gl.year_close.drawings_to_capital` | bool | true | F16 (Owner only) |
| `backup.*` | various | see F20 | F20 |
| `session.idle_minutes.<role>` | int | Cashier 15, others 60 | F01 |

## 5. Screens
Company profile · Number series · Settings (tabs per module) · Printer profiles.

## 6. Data
`company_profile` (single row: name, proprietor, address1..3, phone1, phone2, email, br_no, tax_reg_no, tagline, footer, logo BLOB)
`settings` (key PK, value_json, updated_at, updated_by)
`number_series` (code PK, prefix, next_number, padding, reset_policy NEVER/YEARLY, last_reset_year)
`printer_profiles`, `document_printer_map` — see F19.

## 7. Backend commands
`company_get/update`, `settings_get_all`, `settings_update`, `number_series_list/update`, `printer_profiles_*`.

## 8. Acceptance criteria
- F02-AC-001 Changing the shop phone shows on the next printed document without a restart.
- F02-AC-002 Setting a number series lower than the last used number is refused.
- F02-AC-003 A cashier cannot read `labels.price_code_key`.
- F02-AC-005 New installation → no Comments button and nothing is sent. Feedback comments switched on, a comment pinned to a customer's balance → the message sent holds neither the balance nor the customer's name.
