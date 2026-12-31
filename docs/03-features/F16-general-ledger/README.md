# F16 — General Ledger, Cash & Bank, Periods, Financial Statements

## 1. Purpose
Full double-entry accounts that every business document posts to automatically, plus manual vouchers for expenses and other income, cash and bank books, bank reconciliation, period and year closing, trial balance, profit & loss and balance sheet.

## 2. Actors
Accountant (vouchers, reconciliation, period close), Owner (year close, statements), system (automatic posting).

## 3. Concepts
- **Account** has a type: Asset, Liability, Equity, Income, Expense, and a sub-type for statement layout. Control accounts (Accounts receivable, Accounts payable, Inventory, Commission payable, Tax) accept system postings only.
- **Journal entry**: header (date, period, source, narration) and two or more lines (account, debit or credit, optional party). Σ debit = Σ credit, enforced in the domain and by a database check.
- **Posting map**: business event → account (configurable per category, reason or payment method). Every posting service writes its journal entry inside its own transaction.
- **Fiscal year** (default April–March, `gl.fiscal_year_start_month`) with 12 monthly periods: Open → Closed (Owner can re-open) → year Locked after year-end close.

## 4. Default chart of accounts (seed, editable)

| Code | Name | Type | Used by |
|---|---|---|---|
| 1000 | Cash in hand – Counter | Asset | cash account |
| 1010 | Petty cash | Asset | cash account |
| 1020 | Cheques in hand | Asset | F11 (incl. post-dated) |
| 1040 | Card / transfer clearing | Asset | F06 |
| 1100 | Bank – one per bank account | Asset | bank account |
| 1200 | Accounts receivable (control) | Asset | F10 |
| 1300 | Inventory (control) | Asset | F05 |
| 1400 | Input tax recoverable | Asset | F17 |
| 1500 | Furniture & equipment | Asset | |
| 1510 | Accumulated depreciation | Asset (contra) | |
| 2000 | Accounts payable (control) | Liability | F12 |
| 2100 | Tax payable | Liability | F17 |
| 2200 | Commission payable | Liability | F15 |
| 2300 | Customer advances | Liability | F10 |
| 2400 | Accrued expenses | Liability | |
| 3000 | Capital | Equity | |
| 3100 | Drawings | Equity | |
| 3200 | Retained earnings | Equity | year-end |
| 3900 | Opening balance equity | Equity | go-live (F22) |
| 4000 | Sales – spare parts | Income | per-category mapping possible |
| 4010 | Sales – lubricants | Income | example mapping |
| 4100 | Sales returns | Income (contra) | F07 |
| 4200 | Service & other sales | Income | non-stock lines |
| 4300 | Discount received | Income | F12 |
| 4400 | Stock gain | Income | F05 |
| 4900 | Other income | Income | |
| 5000 | Cost of sales | Expense | F05 |
| 5010 | Purchase price variance | Expense | F13 |
| 5100 | Discount allowed | Expense | F10 |
| 5200 | Stock write-off | Expense | F05 |
| 5300 | Commission | Expense | F15 |
| 6000 | Salaries & wages | Expense | |
| 6100 | Rent | Expense | |
| 6200 | Electricity & water | Expense | |
| 6300 | Telephone & internet | Expense | |
| 6400 | Transport & freight | Expense | |
| 6500 | Bank charges | Expense | F11 |
| 6600 | Repairs & maintenance | Expense | |
| 6700 | Bad debts | Expense | F10 |
| 6800 | Depreciation | Expense | |
| 6900 | Cash over / short | Expense | F06 cash-up |
| 6950 | Rounding | Expense | |
| 6990 | Sundry expenses | Expense | |

## 5. Functional requirements

### 5.1 Chart of accounts
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-001 | Maintain accounts: code (unique, 4–6 digits), name, type, sub-type, parent (grouping), control flag, cash/bank flag, manual posting allowed, active. Accounts with postings cannot be deleted or change type. | M |
| F16-FR-002 | Posting map editor: choose an account for each event key (e.g. `SALE.REVENUE[category]`, `SALE.TENDER.CASH`, `GRN.INVENTORY`, `STOCK.ADJUST.LOSS[reason]`). Go-live is blocked until every key is mapped. | M |
| F16-FR-003 | Bank accounts (bank, branch, account no., GL account, next cheque no.) and cash accounts (counter, petty cash; GL account). | M |

### 5.2 Automatic postings
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-010 | Every posting service (F05–F07, F10–F13, F15, F17) writes its journal entry in the same transaction. The entry references its source document and gets an automatic narration (e.g. "Invoice INV-000123 – Cash"). | M |
| F16-FR-011 | Posting into a Closed period is refused with `PERIOD_CLOSED`. | M |

### 5.3 Manual vouchers
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-020 | **Payment voucher** `PV-`: date, paid from (cash or bank account; cheque → issued cheque in F11), payee, lines (account, description, amount), total; print. | M |
| F16-FR-021 | **Receipt voucher** `RV-`: money received that is not from customers (other income, capital introduced, loans), into cash or bank, with credit lines. | M |
| F16-FR-022 | **Transfer**: cash → bank (non-cheque deposit), bank → cash (withdrawal), bank → bank. | M |
| F16-FR-023 | **General journal** `JV-` (Accountant): free balanced lines on any non-control account; optional automatic reversal on a chosen date. | M |
| F16-FR-024 | Recurring voucher templates (rent, salaries) that create a monthly draft. | C |

### 5.4 Cash & bank books, reconciliation
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-030 | Cash book / bank book per account: date range, opening balance, receipts, payments, running balance, links to documents. | M |
| F16-FR-031 | Dashboard tile: balance per cash and bank account, plus uncleared cheques. | S |
| F16-FR-032 | **Bank reconciliation**: choose bank account and statement date, enter the statement closing balance; list uncleared bank lines (deposits, issued cheques, transfers); tick cleared items (marks cheques Cleared in F11); add bank charges or interest directly (creates a voucher); finish when the difference is zero; save the reconciliation report. | M |
| F16-FR-033 | Import a bank statement CSV and auto-match by amount and cheque no. | C |

### 5.5 Periods and closing
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-040 | Fiscal year set-up (start month); periods created automatically. | M |
| F16-FR-041 | **Close period**: checklist (integrity checks pass, no drafts dated in the period, bank reconciled — warning only) → Closed. The Owner can re-open with a reason. | M |
| F16-FR-042 | **Year-end close**: all periods closed → closing entry moves income and expense balances to Retained earnings (and Drawings to Capital, per setting); year Locked. Balance-sheet balances carry forward automatically. | M |

### 5.6 Reports
| ID | Requirement | Pri |
|---|---|---|
| F16-FR-050 | Trial balance (as of a date or for a period; opening / movement / closing columns). | M |
| F16-FR-051 | Profit & loss (period, compared with previous period or year): sales − returns − cost of sales = gross profit; − expenses + other income = net profit. | M |
| F16-FR-052 | Balance sheet as of a date. Profit not yet closed to equity (all income and expense up to the date while no year-end closing has run) is shown on its own line, so the sheet balances in every year. | M |
| F16-FR-053 | Account ledger: any account, date range, entries with running balance, drill-down to the document. | M |
| F16-FR-054 | Journal register / day book. | M |
| F16-FR-055 | Monthly comparison: 12 months per account. | S |
| F16-FR-056 | Export all reports to PDF / XLSX / CSV. | M |

## 6. Business rules
- F16-BR-001 Σ debit = Σ credit per entry.
- F16-BR-002 Control accounts cannot be used on manual vouchers or journals.
- F16-BR-003 Entries are immutable; corrections are made by reversing entries.
- F16-BR-004 Accounts receivable = Σ customer balances; Accounts payable = Σ supplier balances; Inventory = Σ FIFO value; Commission payable = Σ unpaid commission (integrity checks).
- F16-BR-005 Entry date = document business date; the period is derived from it.
- F16-BR-006 A manual journal line may name a party only if it exists as a customer, supplier or mechanic.
- F16-BR-007 A reconciliation can finish only when its difference is zero, or when it carries a documented reason of 3 to 200 characters. The difference is the statement balance less the expected balance (book balance, less deposits not yet on the statement, plus payments not yet on it).
- F16-BR-008 A bank account has at most one draft reconciliation. A new statement date must be after the last finished statement date of the account, and it cannot be in the future. A finished or cancelled reconciliation is never changed.
- F16-BR-009 A fiscal year locks only when every one of its periods is closed. A locked year and its periods never change: no period is re-opened and nothing is posted into it.
- F16-BR-010 The year-end closing entry is dated on the last day of its fiscal year and is the only posting allowed into a closed period. It is refused unless the year is still open and every earlier fiscal year is locked.
- F16-BR-013 A journal with an automatic reversal date (F16-FR-023) is reversed once, on or after that date, by a reversing entry dated on that day. The date must come after the journal date. A date in a closed period waits, PENDING, until the period is re-opened. A journal reversed by hand first is cancelled, not reversed twice.
- F16-BR-014 Opening balances of a new shop post against account 3900 "Opening balance equity": opening stock through the opening stock count (F05), customer balances through customer notes (F10-BR-006), supplier balances through supplier bills or notes (F12-BR-004), and cash, bank and capital through a general journal. When every balance is in, a general journal moves the balance of 3900 to Capital (3000).
- F16-BR-015 A user who may post to an account may read the list to choose it from, without `gl.view`. The lists hold no balances. Account list: `gl.view`, `gl.accounts.manage`, `gl.voucher`, `gl.journal`, `payables.adjust`, `receivables.adjust`. Cash and bank account lists: `gl.view`, `gl.accounts.manage`, `gl.voucher`, `payables.payment`, `commission.pay`, `gl.bank.reconcile`; the bank list also `cheques.manage`.

## 7. Screens
Chart of accounts · Posting map · Bank & cash accounts · Payment voucher (PV-) · Receipt voucher (RV-) · Transfer · General journal (JV-) · Cash/bank book · Bank reconciliation · Periods · Year-end close · Financial reports · Recurring vouchers · Voucher and journal print.

**Chart of accounts** (Accounts › Chart of accounts; needs `gl.view` or `gl.accounts.manage`, and `gl.accounts.manage` to change). It has a search box and a "show inactive" switch. `↑` `↓` move, `Enter` edits, `Ins` adds an account, `F5` refreshes. The fields are code, name, type, sub-type, manual posting allowed and active. Code and type are fixed for accounts with postings and for control, cash and bank accounts. The dialog has no parent account field.

**Bank and cash accounts:** `F6` new bank account, `F7` new cash account, `Enter` edit, `F5` refresh.

The posting map (F16-FR-002) has no screen yet.

## 7a. Manual voucher screens (slice 19)

- **Screens:** Accounts › Payment, Receipt, Transfer and General journal (`accounts.payment`, `accounts.receipt`, `accounts.transfer`, `accounts.journal`). Payment and receipt share `VoucherScreen` (F6 new, F3 add line, F4 remove line, F7 post, F8 reverse, F9 print, Alt+↑/↓ move through the register). Permissions: `gl.voucher` for posting and reversing, `gl.view` for the register and print. Registers come from `gl_vouchers_list` (kind filter, date range).
- **Transfer:** cash to bank, bank to cash, or bank to bank. Numbered from the `DEP-` series (owner decision 1). The same account on both sides is refused with `SAME_ACCOUNT` (checked in Rust; the screen also checks it before sending).
- **General journal:** debit and credit grid with a balance indicator; posting is refused until debits equal credits. Party type and id are optional fields. Reversal and print use the journal endpoints.
- **Cheque link (F16-FR-020):** a payment voucher paid by CHEQUE writes an issued cheque to the F11 register (`source_type` `VOUCHER_PAYMENT`, migration `0041_voucher_cheques.sql`). Reversing it cancels that cheque while it is still ISSUED; a cleared cheque refuses the reversal with `CONFLICT` (`CHEQUE_NOT_ISSUED`). A cheque needs a cheque number, a bank master and a branch on the bank account, else the voucher is refused before any write (`NO_CHEQUE_NUMBER`, `NO_BANK`, `NO_BRANCH`).
- **Tests:** `crates/sl-app/tests/voucher_cheques.rs` (`f16_fr_020_*`), `crates/sl-app/tests/gl.rs`; `f16_fr_023_day_book_filters_the_journal_register_by_source`; UI `ui/src/lib/api/bridge/BridgeVouchers.test.ts`, `ui/src/screens/f16-ledger/voucher.logic.test.ts`.

## 8. Data
`gl_accounts` (id, code UNIQUE, name, type, sub_type, parent_id, is_control, control_kind AR/AP/INVENTORY/COMMISSION/TAX/NULL, is_cash, is_bank, allow_manual, is_active)
`fiscal_years` (id, name, start_date, end_date, status OPEN/LOCKED) · `gl_periods` (id, fiscal_year_id, period_no, start_date, end_date, status, closed_by, closed_at)
`journal_entries` (id, number — `JE-` automatic / `JV-` manual, business_date, period_id, source_type, source_id, narration, status POSTED/REVERSED, reversal_of_id, created_by, created_at)
`journal_lines` (id, entry_id, line_no, account_id, debit, credit, description, party_type CUSTOMER/SUPPLIER/MECHANIC/NULL, party_id, bank_reconciliation_id NULL, cleared_date NULL)
`journal_scheduled_reversals` (id, entry_id UNIQUE, reversal_date, status PENDING/DONE/CANCELLED, reversal_entry_id NULL, scheduled_by, scheduled_at, settled_at) — migration `0042_journal_scheduled_reversals.sql`; see §15.
`posting_map` (event_key, qualifier NULL, account_id)
`bank_accounts` (id, bank_id, branch, account_no, gl_account_id, next_cheque_no, is_active) · `cash_accounts` (id, name, gl_account_id)
`gl_vouchers` (id, number, kind PAYMENT/RECEIPT/TRANSFER/JOURNAL, business_date, cash_account_id NULL, bank_account_id NULL, payee, total, journal_entry_id) · `gl_voucher_lines` (voucher_id, account_id, description, amount)
`bank_reconciliations` (id, bank_account_id, statement_date, statement_balance, book_balance, expected_balance, difference, difference_reason, status DRAFT/FINISHED/CANCELLED, cleared_count, finished_at, finished_by, cancelled_at, cancelled_by, created_at) · `bank_reconciliation_items` (reconciliation_id, journal_line_id, cleared)
Migration `0034_year_close.sql` replaces the two insert guards on `journal_entries` and `journal_lines`: a `YEAR_CLOSE` entry is accepted into period 12 while its year is OPEN, and nothing is accepted into a LOCKED year. It adds triggers so a locked year's periods cannot change, and so a year locks only when no period is open (F16-BR-009, F16-BR-010). Closing entries carry `source_type = 'YEAR_CLOSE'`, and the profit and loss statement leaves them out.

Migration `0033_bank_reconciliation.sql` rebuilds `bank_reconciliations` with the lifecycle columns and CHECKs (a finished row needs its finish fields, a non-zero difference needs a reason), a partial unique index for one draft per bank account, and triggers: a reconciliation cannot be deleted, its identity fields cannot change, items change only while the reconciliation is a draft, and a journal line is cleared only by a draft of its own bank GL account (`journal_lines_recon_once`, `journal_lines_recon_pair`, `journal_lines_recon_link`). It also grants `gl.bank.reconcile` to Owner, Manager and Accountant.

## 9. Backend commands
`gl_accounts_*`, `posting_map_get/update/validate`, `bank_accounts_*`, `cash_accounts_*`, `gl_voucher_post/reverse/print`, `gl_journal_post` (optional `reversal_date`), `gl_journal_reverse`, `gl_journal_reversals_run`, `cash_book(account, from, to)`, `bank_book(account, from, to)`, `bank_rec_list/start/get/toggle/add_adjustment/finish/cancel/report`, `periods_list/setup/close/reopen`, `year_close_preview(fiscal_year_id)` (checklist, warnings and the closing amounts; writes nothing), `year_close(client_request_id, fiscal_year_id, acknowledged_warnings)`, `trial_balance`, `profit_and_loss`, `balance_sheet`, `gl_account_history`, `day_book`.

## 10. Acceptance criteria
- F16-AC-001 After any mix of 1,000 generated documents, trial balance debits = credits and all control-account checks hold.
- F16-AC-002 Posting an invoice dated in a closed period fails with `PERIOD_CLOSED` and nothing is written.
- F16-AC-003 Rent payment voucher of 25,000 by cheque → Dr Rent, Cr Bank; the cheque appears uncleared in reconciliation.
- F16-AC-004 Year close moves net profit to Retained earnings; income and expense balances start the new year at zero. Example: sales 3,000.00 and rent 1,200.00 in the year give a closing entry that credits Retained earnings 1,800.00; the next year's profit and loss starts at 0.00.
- F16-AC-005 A manual journal line on Accounts receivable is refused.

## 11. Implementation status (slice 9)

Implemented in migration `0017_gl_core.sql`, `sl-domain::gl`, `sl-app` (`gl_accounts`, `gl_periods`, `gl_entries`, `gl_reports`, `ledger`), `sl-contract::gl` and the `gl_*`, `posting_map_*`, `bank_accounts_*`, `cash_accounts_*`, `periods_*`, `trial_balance`, `profit_and_loss`, `balance_sheet`, `day_book` commands.

- **Chart:** default chart from §4 seeded once (idempotent, editable by the Owner). Cash `1000`/`1010` seeded; bank accounts get their own GL account in `1100–1199` when created. Control accounts `1200`, `1300`, `1400`, `2000`, `2100`, `2200` refuse manual lines (F16-BR-002). Codes are 4–6 digits; code and type are frozen once an account has postings.
- **Posting map:** seeded for every event key except the two bank-linked keys `SALE.TENDER.BANK` and `RECEIPT.BANK`, so `posting_map_validate` reports them until the owner maps them. Mapping checks the account type against the key's expected type. A key that posts to a control sub-ledger also needs that control account: `SALE.INVENTORY`, `GRN.INVENTORY` and `STOCK.INVENTORY` need `INVENTORY`; `GRN.PAYABLE` and `PAYMENT.SUPPLIER` need `AP`; `RECEIPT.AR`, `SALE.TENDER.ON_ACCOUNT` and `SALE_RETURN.AR` need `AR`; `COMMISSION.PAYABLE` needs `COMMISSION`; `TAX.INPUT` and `TAX.OUTPUT` need `TAX`. Both the update and the go-live validation check this (`PostingKeySpec.control`).
- **Posting engine:** `ledger::post_entry` runs inside the caller's transaction and refuses, before any write, an unmapped key, an inactive account, an unbalanced entry (F16-BR-001) or a closed period (F16-FR-011). M3/M4 callers use it; no separate posting path exists.
- **Vouchers:** `gl_voucher_post` (PAYMENT / RECEIPT, methods CASH / CHEQUE / BANK_TRANSFER, transfers between cash and bank). Numbers `PV-`, `RV-`, `DEP-`; the journal entry is `JE-`. A cheque takes the bank's `next_cheque_no`. Reversal creates a new reversing entry and marks the original `REVERSED` (F16-BR-003).
- **Journals:** `gl_journal_post` (manual, `JV-`), with party tags per line. `gl_journal_reverse` refuses system entries (`SYSTEM_ENTRY`) and reversals of reversals.
- **Periods:** `periods_setup` creates a fiscal year and 12 periods; a date selects its period (F16-BR-005). `periods_close` refuses unbalanced entries and draft documents in range, and asks for acknowledgement of `BANK_NOT_RECONCILED` warnings. `periods_reopen` is Owner-only and needs a reason of at least 3 characters.
- **Reports:** trial balance (balanced flag), profit and loss (with optional comparison period), balance sheet (with current-year profit), account history (running balance), day book (paged).
- **Integrity:** IC-5 (every journal entry has at least two lines and balances) is in `check_db`.

Tests: `crates/sl-app/tests/gl.rs` (19 service tests, spec ids in names), unit tests in `sl-domain::gl`, and schema, permission-matrix and immutability tests in `sl-infra-sqlite`.

### Cash book, bank book and bank reconciliation (slice 13)

- **Books (F16-FR-030):** `cash_book` and `bank_book` take the account's own id and an optional date range. Opening is the balance before `from`; each line carries its receipt (debit), payment (credit), running balance and `cleared_date`. Permission: `gl.view` or `gl.bank.reconcile`.
- **Reconciliation (F16-FR-032):** `bank_rec_start` takes the bank account, statement date and statement balance; the draft lists the bank GL account's lines dated up to the statement date that are not yet cleared. `bank_rec_toggle` ticks or unticks one line of that account. `bank_rec_add_adjustment` posts a bank charge (payment, GL 6500) or interest (receipt, GL 4900) as a voucher on the bank account and ticks it at once; it follows the back-dating rule. `bank_rec_finish` saves the figures, marks the ticked lines cleared with the statement date, and sets F11 cheques deposited for those lines to Cleared. `bank_rec_cancel` discards a draft. `bank_rec_report` returns a finished reconciliation with its saved figures. The F18 bank reconciliation report reads the saved reconciliations.
- **Rules:** F16-BR-007, F16-BR-008 (§6). Starting a second draft for one account returns `RECONCILIATION_IN_PROGRESS` with the open draft's id, and the screen opens it.
- **Period close:** `BANK_NOT_RECONCILED` is acknowledged per account, with the key `BANK_NOT_RECONCILED:<gl code>`.
- **Screens:** Accounts menu: bank and cash accounts (list, create, edit; writes need `gl.accounts.manage`), cash book and bank book (account, date range, running balance, Report / print through the F18 viewer), bank reconciliation (start, tick, charge or interest, finish with a reason when the difference is not zero, cancel, saved list).
- **Tests:** `crates/sl-app/tests/bank_rec.rs` (`f16_fr_030_*`, `f16_fr_032_*`, `f16_br_007_*`, `f16_br_008_*`); unit tests in `sl-domain::bank_rec`; schema and permission-matrix tests in `sl-infra-sqlite`; UI tests in `ui/src/lib/api/bridge/BridgeLedger.test.ts` and `ui/src/screens/f16-ledger/ledger.logic.test.ts`.

### Deferred

- Year-end close: done in slice 17, see §12.
- Bank statement import and auto-match (F16-FR-033, Could): the reconciliation is manual.
- Dashboard tile: the cash and bank total is done in slice 17 (§12). Uncleared cheques are shown as the count of uncleared bank lines, not as a separate tile.
- Voucher and journal printing is built (slice 18, §14). Manual vouchers and journal entries print from their screens (F9). CSV and Excel export: see §15.
- Automatic reversal on a chosen date (F16-FR-023, optional): built in slice 20, see §15.
- Monthly comparison in reports (F16-FR-055); recurring journal templates (C). Recurring voucher templates are built (slice 18, §14).
- Failure-injection rollback tests (`FailAfter` in the testkit is not built yet). Rollback is covered by refusals that happen before any write.

### Owner decisions needed

1. **Transfers use `DEP-`** (bank deposit series) instead of a new `TR-` series. Confirm, or ask for a `TR-` series in a later migration.
2. **Bank-linked posting keys** (`SALE.TENDER.BANK`, `RECEIPT.BANK`) are unmapped until the owner picks the bank account in the posting map.
3. **Control flags:** `1400` and `2100` are both `TAX` control accounts; confirm that the tax engine (off by default) should use the two accounts this way.
4. **Owner-only setup:** `gl.accounts.manage` (chart, posting map, bank and cash accounts, fiscal periods) and `gl.period.reopen` are Owner-only. Confirm this for the chart and the posting map.
5. **Bank-not-reconciled warning** on period close is an acknowledgement, not a block. Confirm.

## 12. Review fixes (slice 12)

- **Balance sheet (F16-FR-052):** `current_year_profit` is the profit not yet closed to equity: every income and expense posting up to the as-of date. Year-end closing does not post closing entries yet, so earlier years' profit is still unclosed; limiting it to the current fiscal year left the sheet unbalanced after the first year.
- **Period close (F16-FR-041):** refuses while any draft or open document is dated in the period: sales invoices and GRNs (as before), and now purchase returns and stock adjustments in `DRAFT`, and stock counts in `DRAFT` or `COUNTING`.
- **Party check (F16-BR-006):** a journal line with a party type must name an existing customer, supplier or mechanic.
- **Dates:** documents posted through `document_date` (GRN, purchase return, stock adjustment and count, voucher, journal) refuse future dates and need `documents.backdate` for a date before today.
- Tests: `crates/sl-app/tests/gl.rs` (`f16_ac_001_generated_documents_keep_the_trial_balance_balanced`, `f16_ac_005_a_manual_journal_line_on_receivables_is_refused`, `f16_br_004_a_journal_party_must_exist`, `f16_rpt_003_balance_sheet_balances_across_two_fiscal_years`), `crates/sl-app/tests/stock.rs` (period close with open stock documents).

## 12. Year-end close (slice 17)

- **Closing (F16-FR-042, F16-AC-004):** `year_close` runs in one transaction and is idempotent per `client_request_id`. It refuses, with the first failing check as the reason, when the year is locked (`YEAR_LOCKED`), a period is open (`PERIODS_OPEN`), an earlier fiscal year is not locked (`PRIOR_YEAR_OPEN`), a journal entry does not balance (`UNBALANCED_ENTRIES`), a draft document is dated in the year (`DRAFT_DOCUMENTS`), or the retained earnings (3200), capital (3000) or drawings (3100) account is missing from the chart (`ACCOUNT_MISSING`). Uncleared bank lines in the year are a warning (`BANK_NOT_RECONCILED:<code>`) that must be acknowledged.
- **Closing entry:** each income and expense balance of the year is cleared to zero, and the net is posted to Retained earnings 3200 (a profit credits it). The entry is numbered `JE-`, dated the last day of the year and posted into its last period. When setting `gl.year_close.drawings_to_capital` is on (default on, Owner only), the drawings balance (3100) moves to Capital (3000). No entry is written when the year has nothing to close.
- **After the close:** the year is LOCKED, and the next fiscal year is created with its periods when it does not exist. Balance sheet balances carry forward through the closing entry; the profit and loss statement of the closed year excludes its own closing entry. The balance sheet's unclosed profit still counts the closings, so it is the profit since the last close.
- **Permission:** `gl.year.close` (Owner only) for the preview and the close. Re-opening a period of a locked year is refused with `YEAR_LOCKED`, and so is posting into it (`PERIOD_CLOSED`).
- **Screen:** Accounts → Periods and year-end. Lists the fiscal years and their periods; F7 closes the selected period (with acknowledgement of warnings), F8 re-opens it with a reason (Owner), F6 creates a fiscal year, F10 opens the year-end wizard. The wizard shows the checklist, the net result, the drawings moved and the warnings; the close is enabled only when every check passes, every warning is acknowledged and the year name is typed.
- **Dashboard (F16-FR-031, partial):** the cash and bank tile shows the total balance of all cash and bank GL accounts, with the number of bank lines not yet cleared as the second figure. Balances per account are in the cash and bank books.
- **Decisions taken in slice 17:** the closing entry is dated on the last day (not the first day of the next year), so the year-end balances of income and expense are zero; the year closes only after every earlier year is locked; the next year is created automatically. Owner to confirm.
- **Deferred:** bank statement CSV import and auto-match (F16-FR-033, Could); recurring journal templates (F16-FR-024, Could); CSV and Excel export (F16-FR-056); monthly comparison (F16-FR-055). Voucher printing was deferred here and is built in slice 18.
- **Tests:** `crates/sl-app/tests/year_close.rs` (`f16_ac_004_*`, `f16_fr_041_*`, `f16_fr_042_*`), `crates/sl-domain/src/gl.rs` (`f16_fr_042_*`), `crates/sl-app/tests/gl.rs` (`f16_fr_031_*`); UI `ui/src/screens/f16-ledger/periods.logic.test.ts` and `ui/src/lib/api/bridge/BridgeLedger.test.ts`.

## 14. Recurring vouchers and voucher printing (slice 18)

- **Recurring voucher templates (F16-FR-024, partial):** a template is a PAYMENT or RECEIPT voucher with a code, a name, a paid-from or paid-to account (cash, or a bank account for bank transfer), a payee, a due day of the month (1–28) and a start and optional end period. Its lines are the same as a manual voucher's (account, description, amount above zero). Migration `0039_recurring_vouchers.sql`.
- **Generation (F16-BR-011):** `recurring_generate` (as of a date, not in the future) creates one DRAFT instance per active template per due month, idempotent on the template and period. Nothing is posted by generation. It runs on request (screen F5); there is no scheduler.
- **Posting and skipping (F16-BR-012):** `recurring_instance_post` posts a draft through the manual voucher path (same rules, same `document_date` checks; a past due date needs `documents.backdate`). It is idempotent per instance and creates one dated voucher. `recurring_instance_skip` needs a reason of 3–200 characters and is final.
- **Rights:** templates are maintained with `gl.accounts.manage` (Owner); generating, posting and skipping need `gl.voucher`; viewing needs `gl.view`.
- **Screen:** Accounts → Recurring vouchers. The template list, the due-month list (defaults to DRAFT), F4 edit, F6 new, F5 generate, F7 post, F8 skip, F9 print the voucher of a posted month (it opens the F19 preview; `F8` there prints and logs it).
- **Voucher and journal printing (F16-FR-020, F16-FR-023):** `gl_voucher_print` and `gl_journal_print` print through the F19 pipeline with the `GL_VOUCHER` and `GL_JOURNAL` document types (dot-matrix and A4 built-in templates, migration `0040_voucher_print_templates.sql`). The print needs `gl.view`. A voucher or journal is not updated by printing; its copies are counted from the print log, so a copy number is never lost.
- **Tests:** `crates/sl-app/tests/recurring.rs` (`f16_br_011_*`, `f16_br_012_*`, `f16_fr_024_*`), `crates/sl-app/tests/print_vouchers.rs` (`f16_fr_020_*`, `f16_fr_023_*`), `crates/sl-domain/src/recurring.rs` (`f16_fr_024_*`, `f16_br_011_*`); UI `ui/src/screens/f16-ledger/recurring.logic.test.ts`.
- **Still not built:** recurring journal templates (F16-FR-024 covers vouchers only); a scheduler; a closed-period refusal test for posting a recurring draft.

## 15. Final gaps before E2E (slice 20)

- **Automatic reversal (F16-FR-023, F16-BR-013).** `gl_journal_post` takes an optional `reversal_date` (after the journal date, else `REVERSAL_DATE_NOT_AFTER`). The journal and its schedule are written in one transaction (`journal_scheduled_reversals`, migration `0042`, PENDING). The schedule is settled once: DONE with the reversing entry (`reversal_entry_id`, dated on the chosen day, through the same reversal path as a manual reversal and with the scheduling user as the reversing user), or CANCELLED when the journal was reversed by hand first. Triggers refuse a changed journal or date, a settled row being changed and any delete.
- **When due entries are settled (deterministic, no background scheduler):** `gl_journal_reversals_run` (needs `gl.journal`; the Journal screen calls it when it opens), and `periods_close` (before its checks, so due reversals are in the period's figures). Each run returns `reversed`, `blocked` (a date in a closed period, left PENDING until the period is re-opened) and `cancelled`. A run is idempotent: a DONE row is never reversed again. Each reversal writes audit `gl_journal.auto_reversed`; the schedule writes `gl_journal.reversal_scheduled`. No run happens at login (the login path does no background work), so due reversals settle at the next Journal screen visit or period close.
- **Journal screen:** "Reverse automatically on" checkbox and reversal date (required and after the date when checked); the register shows each entry's automatic reversal as "On dd-mm-yyyy", "Reversed dd-mm-yyyy" or "Cancelled".
- **Exports (F16-FR-056):** the voucher register is now a report (`voucher_register`, GL view, date range, totals of POSTED vouchers), exported to CSV and XLSX with the screen totals like every other report. The day book exports the journal lines (F16-FR-054); the trial balance, ledger, books and tax reports export as before.
- **Tests:** `crates/sl-app/tests/journal_reversal.rs` (`f16_fr_023_*`: due on its date and idempotent, date guard, manual reversal cancels, closed period blocks until re-opened, period close settles due reversals, the register shows the schedule); `crates/sl-app/tests/reports_accounts_system.rs` (`f16_fr_056_voucher_register_*`); UI `voucher.logic.test.ts` (`f16_fr_023_*`).
- **Live check:** see [dev-environment.md](../../04-plan/dev-environment.md) (slice 20).
- **Not built:** the item and party tax fields in their screens (F17 §10); recurring journal templates (F16-FR-024 covers vouchers only); the scheduler and login-time settlement; bank statement import; monthly comparison in the register.

