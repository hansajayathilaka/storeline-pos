# Data Conventions

Every feature follows these rules.

## 1. Types

| Concept | Storage (SQLite) | Rust | TypeScript | Notes |
|---|---|---|---|---|
| Money | `INTEGER` cents | `Money(i64)` | `number` (cents) | Never floating point |
| Quantity | `INTEGER` thousandths | `Qty(i64)` | `number` | 3 dp (litres of oil, metres of cable); UI drops trailing zeros |
| Percentage | `INTEGER` basis points (1 % = 100) | `Pct(i32)` | `number` | 12.5 % = 1250 |
| Unit price | `INTEGER` cents | `Money` | | |
| Business date | `TEXT` `YYYY-MM-DD` | `Date` | `string` | |
| Timestamp | `TEXT` ISO-8601 UTC, fixed millisecond precision `YYYY-MM-DDTHH:MM:SS.mmmZ` | `OffsetDateTime` | `string` | Shown in Asia/Colombo time; the fixed width keeps text order equal to time order |
| Text | `TEXT` UTF-8 | `String` | `string` | Trimmed; codes upper-case |
| Boolean | `INTEGER` 0/1 | `bool` | `boolean` | |
| Enum | `TEXT` + `CHECK` | enum | string union | |
| Id | `INTEGER PRIMARY KEY` | newtype per table | `number` | Business codes are separate, unique columns |

## 2. Rounding

| Rule | Value |
|---|---|
| Line amount | `round_half_up(qty × net unit price, 2)` |
| Discount amount | `round_half_up(price × pct / 10000, 2)` |
| Retail rounding (setting `pricing.retail_rounding`, default ON at GRN pricing) | Whole rupees; last digit 0–3 → 0, 4–7 → 5, 8–9 → +10; prices ≤ Rs 10 unchanged |
| Invoice total rounding | Setting: none (default) / nearest Rs 1 / nearest 50 cents; difference posted to the "Rounding" account |
| FIFO cost | Calculated with 4 extra decimals internally; rounded to cents when posted |

## 3. Document numbering

- One number series per document type in `number_series` (prefix, next number, padding, optional yearly reset).
- Numbers are allocated inside the posting transaction, so there are no gaps and no duplicates.
- Defaults: Invoice `INV-000001`, Sales return `SR-`, Quotation `QT-`, Proforma `PF-`, Insurance bill `INS-`, GRN `GRN-`, Purchase return `PR-`, Receipt `RC-`, Supplier payment `SP-`, Customer credit/debit note `CN-`/`DN-`, Supplier credit/debit note `SCN-`/`SDN-`, Stock adjustment `ADJ-`, Stock count `CNT-`, Payment voucher `PV-`, Receipt voucher `RV-`, Journal `JV-` (manual), automatic journal entry `JE-` (created by vouchers and posting), Commission payment `CP-`, Bank deposit and bank-to-cash transfer `DEP-` (F16 transfers use this series; no separate `TR-` series), Tax invoice `TAX-`.

## 4. Document life cycle

```
Draft ──post──► Posted ──void (same day, permission)──► Voided
                   └── corrections: return / credit note / reversing entry
```

- Drafts can be edited and parked. They have no effect on stock or accounts.
- Posted documents are read-only and keep a **snapshot** of names, descriptions and prices. Later changes to master data don't alter them.
- A void creates reversing entries. The number stays used and the document is marked VOID.

## 5. Common columns

| Column | Meaning |
|---|---|
| `id` | Surrogate key |
| `created_at`, `created_by` | Always |
| `updated_at`, `updated_by`, `row_version` | Masters (optimistic concurrency) |
| `is_active` | Masters: deactivate instead of delete |

Posted documents also have: `status`, `business_date`, `posted_at`, `posted_by`, `printed_count`, `client_request_id` (idempotency).

## 6. Codes and search

- Business codes (item, customer, supplier, mechanic) are unique, case-insensitive, stored upper-case, up to 20 characters.
- Search uses SQLite FTS5 over code, part number, description, make, category, vehicle, bin location and barcode.

## 7. Business date

- Defaults to today. Back-dating needs `documents.backdate` and an open accounting period. A future date is refused on every save and on posting. A draft's date is checked again when it is posted, because the day may have passed or the poster may lack `documents.backdate`.
- Future dates are not allowed, except cheque dates.

## 8. Parties

A walk-in sale has `customer_id = NULL` plus an optional typed name and phone. Party name and address are copied onto every document.
