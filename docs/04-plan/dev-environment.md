# Development Environment

## 1. Install (Windows 10/11 x64)

| Tool | Notes |
|---|---|
| Microsoft C++ Build Tools | "Desktop development with C++" workload (Tauri and bundled SQLite need MSVC) |
| WebView2 Runtime | Already present on Windows 11 and updated Windows 10 |
| Rust via `rustup` | The toolchain in `rust-toolchain.toml` installs automatically on first `cargo` call |
| Node.js LTS | Then `corepack enable` so the pinned pnpm version is used |
| Cargo tools | `cargo install cargo-nextest cargo-deny cargo-llvm-cov` (the Tauri CLI comes from `ui/package.json`, `@tauri-apps/cli`) |
| Playwright browsers | `pnpm -C ui exec playwright install chromium` |
| Git | |

Linux works for the core crates (`sl-domain`, `sl-app`, `sl-infra-sqlite`), the HTTP dev backend and the desktop shell (a `.deb` build and a headless launch test). Raw printing (spike S2) is built and tested on Windows only.

**Linux desktop packages** (Ubuntu 24.04 or newer; the same list the CI `desktop` job installs):

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev librsvg2-dev \
  libayatana-appindicator3-dev libxdo-dev patchelf xvfb
```

`xvfb` is only for the headless launch test (`xvfb-run`). On Windows the desktop shell needs the WebView2 Runtime, which Windows 10 (updated) and Windows 11 already have.

## 2. Everyday commands

| Task | Command |
|---|---|
| Desktop app with hot reload | `pnpm -C ui tauri:dev` (runs `pnpm -C ui dev:tauri`, which starts Vite with `VITE_TRANSPORT=tauri` on `127.0.0.1:5173`, then the window) |
| Desktop UI bundle only | `pnpm -C ui build:tauri` (writes `ui/dist-tauri`, the folder the app embeds) |
| Desktop installer | Windows: `pnpm -C ui tauri:build --bundles nsis` (NSIS, per-machine, WebView2 offline installer). Linux: `pnpm -C ui tauri:build --bundles deb`. Output in `target/release/bundle/` |
| Desktop shell check | `cargo clippy -p storeline-desktop --all-targets -- -D warnings` |
| Browser dev mode (HTTP transport) | `cargo run -p sl-server -- --dev` and `VITE_TRANSPORT=http pnpm -C ui dev` |
| Serve the built UI + API (one binary) | `pnpm -C ui build && cargo run -p sl-server --features embed-ui` |
| All Rust tests | `cargo nextest run --workspace` |
| One crate | `cargo nextest run -p sl-domain` |
| Regenerate TS contract | `cargo xtask codegen` |
| Full local CI | `cargo xtask ci` (includes `cargo deny` and the UI checks when installed) |
| Search performance gate | `cargo nextest run -p sl-infra-sqlite --release --run-ignored only -E 'test(nfr_per_001)'` |
| CI-style test run (JUnit in `target/nextest/ci/`) | `cargo nextest run --workspace --profile ci` |
| UI checks | `pnpm -C ui check`, `pnpm -C ui lint`, `pnpm -C ui test` |
| Import dry run | `cargo run -p sl-cli -- import --source legacy/raw-data/BAJAJ --target target/import-test.db --dry-run` |
| Integrity check | `cargo run -p sl-cli -- check --db <file>` |
| Release archive for this OS (UI + `sl-server` + `sl-cli`, with `SHA256SUMS`) | `cargo xtask release` (`--dry-run` to preview; output in `target/release-artifacts/`) |

### Production transport

The UI transport is chosen in `ui/src/lib/api/runtime.ts` (`selectTransport`):

| Build | Transport | Reaches |
|---|---|---|
| Web archive (`pnpm -C ui build`, `.env.production`: `VITE_TRANSPORT=http`, `VITE_PROTOTYPE=false`) | HTTP, same origin `/api/<command>` | the real backend, through the bridge |
| Desktop (`build:tauri`, `.env.tauri`: `tauri`) | Tauri `invoke` | the real backend in Rust, through the bridge |
| Dev (`pnpm -C ui dev`, no `VITE_TRANSPORT`) | mock | the in-memory prototype (demo accounts, demo panel) |
| `VITE_TRANSPORT=mock` (explicit) | mock | e.g. the Firebase preview build |
| `VITE_TRANSPORT=http pnpm -C ui dev` | HTTP via the Vite `/api` proxy | `sl-server --dev` |

Inside the Tauri webview the transport is `tauri` even without the variable. The desktop app keeps the session in Rust, so the UI never holds a token in that mode. A production build with no `VITE_TRANSPORT` uses `http`, never the mock; the mock module is left out of production bundles.

**The bridge** (`ui/src/lib/api/bridge/`). Screens call `api.<area>.<method>` with the UI's names and shapes. `BridgeTransport` (Tauri) and `HttpBridgeTransport` (HTTP, keeps the bearer token) translate each UI command to the sl-contract command and DTO (`routes.ts`, `translate-admin.ts`, `translate-master.ts`). Every UI command is either mapped or listed in `UNMAPPED` with the reason; the compile-time check and `coverage.test.ts` enforce that. A command that is not wired fails with `NOT_IMPLEMENTED` and sends nothing. Names the UI sends (make, category, unit, vehicle) are resolved to ids through a cached `refdata_list`; a create or update with an unknown name fails with `VALIDATION` on that field.

**Wired so far** (real backend, verified against `sl-server` with the seed fixture; slices 1 to 7):

- Session: `auth_login`, `auth_logout`, `auth_session` (restore), `auth_approve`.
- Admin (F01, F02): users (list, create, update, deactivate, reset secret), roles (list, update), permission catalogue, company (get, update), settings (get all, update), number series (list, update), printer profiles (list). Audit search (F21).
- Reference lists: `refdata_list` (one composed list from five backend calls).
- Items (F04): search (with category, make and vehicle filters), get, card, create, update (with deactivate through `items_deactivate`), suggest code.
- Customers (F10): search, get, card, create, update.
- Suppliers (F12): search, get, card.
- Mechanics (F15): list, overview, card.
- Stock (F05, slice 2): on hand (name, category, make and low-stock filters; FIFO value when visible), item history (dates; GRN number on GRN movements), valuation (as of a date; category and make filters).
- Purchasing, GRN (F13, slice 2): new draft, save draft, calculate line, validate, post, get (by id or number), search (drafts resume with their full draft), print (plain text as lines).
- Counter sales (F06, slice 3): new draft, save draft, list drafts (resume), validate, post (cash, card, cheque and on-account tenders; warnings refused until the screen acknowledges them; one approval token for one rule), get (by id or number), search, void, print (plain text).
- Sales returns (F07, slice 3): return from a posted invoice, validate, post (with warnings acknowledged and an approval token), list (posted returns, read in full).
- Receipts and receivables (F10, slice 3): receipt validate and post (auto-allocated to the oldest open debits; the rest is an advance; cheque tenders with the bank named as the bank list has it), open items, ledger (with a brought-forward row), ageing.
- Cheques (F11, slice 3): register search (direction, status, party, due filter, cheque number) and clear. A cheque must be deposited before it can be cleared.
- Day summary and cash-up (F06, slice 7): `sales_day_summary` (per user or all users, for a date; cash, credit, returns, cheques, card, receipts on account, cash receipts and expected cash; a user without `reports.sales` sees only their own figures), `cash_up_create` (the draft for a user's day with the expected cash by the books) and `cash_up_post` (the count by denomination; a difference needs a `sales.cash_up.approve` token and posts to Cash over/short; a repeated request id returns the first result).
- Backups (F20, slice 7): `backup_list` (history, newest first), `backup_run` (an online copy to the backups folder with a manifest, by any user), `backup_verify` (file hash and `integrity_check`; a failed check is stored and returned, not raised). Restore is not wired (see below).
- Payables (F12, slice 4): the supplier ledger (`ap_ledger`, with a date range). The supplier card now reads its open items, ledger, overdue total and last GRN from the backend payables.
- Labels (F14, slice 4): label templates, preview from a posted GRN (the backend label job is kept per user, GRN and template, so a refresh adds no job), and print (each print is its own job, with its output file under `print-out`). The sheet is the backend's own render: text for dot-matrix and thermal, an image for A4.
- Reports and dashboard (F18, slice 5): run, export (CSV and XLSX) and print (text preview) for the four reports the backend serves (daily sales summary, invoice register, stock valuation, receivables ageing); per-user presets; the owner dashboard tiles. Each report's figures are the same on screen, in the file and on the print. Other catalogue reports stay greyed out.
- Quotations (F08, slice 6): new draft, validate (prices a draft without saving it), save, list (the search by status, date, customer, amount and number), get (by id or number) and convert to a sales invoice draft (whole or partial, with re-pricing for an expired quotation). A save with no quotation id creates the quotation first. A save leaves the quotation a DRAFT. Convert on a DRAFT first calls `quotation_issue` (the bridge reads the status with `quotation_get`), then converts; an issue refusal (for example no lines) is returned as is and nothing is converted. An expired quotation converts only with `reprice` set; without it the backend refusal comes back. Quotations never touch stock, receivables, the ledger or commission. Revise, cancel, duplicate and print are backend commands the screen does not call yet; issue is called only inside convert.
- Printers and templates (F19, F02, slice 4): the printer set-up (profiles, the shop-wide document map, the templates, and the newest posted invoice and GRN as the samples), the template list, and print preview of a sales invoice or a GRN as text. A named template previews on its own printer kind. An A4 or A5 template renders an SVG page the screen cannot show yet, so its preview is refused with `NOT_IMPLEMENTED`.

**Not wired yet** (each returns `NOT_IMPLEMENTED` with its reason in `UNMAPPED`): cheque deposit and cheque return (`cheque_action`: a deposit needs a bank account, a return needs the reason, the charges and whether to recover them, and the screen sends none of these), insurance claim bills (F09: backend and print built in slice 6, no screen yet), a separate issue action for quotations (the convert issues a draft itself; the screen has no Issue button), revise, cancel, duplicate and print of quotations (backend built, the screen has no call for them yet), other catalogue reports (no backend command yet), backup restore and test restore (F20-FR-006, owner only; no backend command yet, so restore stays a CLI job and the screen keeps it disabled), backup settings and integrity-check runs (no screen yet), user and role reads by id (`users_get`, `roles_get`: the screens read the lists), purchase returns (the UI does not call them yet), stock counts and stock adjustments (the UI does not call them yet), receipt reversal and credit application (not in the UI contract). The backend has commands the screens do not call, so the bridge does not send them: print document and print log (the per-document print commands print for the screens), the label reprint, the OS printer list, printer test pages, and template editing. The AP ageing and payment proposal have no UI command either.

**Known gaps in the bridge** (decided, not hidden):

- Warnings (duplicate mobile, credit limit and similar) come back as `VALIDATION` with `details.warnings`. The UI has no acknowledge step yet, so the save is refused with the message, not silently forced.
- Clearing `min_price` or the preferred supplier on an item is not expressible in the backend update contract; the bridge leaves them unchanged.
- Reactivating an item is not in the contract; `is_active: true` is ignored and the reply shows the true state.
- Item cost fields are `null` in the backend without `items.view_cost`; the bridge reads them as 0 and `can_see_cost` is false.
- GRN and stock cost fields follow the same rule: unit cost, landed cost, values and totals read as 0 without `items.view_cost`; the optional FIFO value and movement value are left out.
- A GRN draft has no backend id until it has a supplier (the backend needs one). Validating a draft saves it first, because the backend checks the stored draft. Each validate therefore writes a `grn.draft_saved` audit row. A dedicated validate-a-draft command would avoid that; it is a backend change, not made here.
- The stock on-hand list asks the backend item search for at most 200 items, so a filter that matches more shows the first 200. The backend has no filtered on-hand query; adding one is the fix.
- The bridge computes `below_reorder` (on hand below a set reorder level) and the low-stock filter. The backend has no low-stock rule yet, so this is a bridge calculation; CLAUDE rule 5 wants it in `sl-app`.
- A movement's source number is filled only for GRN movements; sales and other sources show blank until their lookups are wired. `user_code` is blank (the backend movement has no user).
- Printing a GRN uses the one text template the backend renders; the dot-matrix or thermal choice does not change the text yet.
- GRN list rows carry no payment type, invoice date or posting time (the backend summary does not have them); the GRN view gets them from `grn_get`.
- Permission and setting descriptions arrive as keys (`description_key`); the UI shows them as given until the catalogue text exists.
- Sales search matches the invoice number only (the backend has no customer-name search); the query box is a number search.
- A sales draft is a backend invoice from its first `sales_invoice_new_draft`. The backend keeps a cheque tender's number and date on a draft but not its bank or branch, so a resumed cheque tender asks for the bank again before it saves.
- A percent invoice discount is saved as the backend's cents; a draft read back shows the cents and a percent of 0.
- Each invoice in a search or a draft list is read in full (one call per row), so a large list makes many calls.
- The backend voids an invoice without a request id: a retry after a lost reply gets the refusal (already void), not the first result. A sale that left stock unfunded (sold below zero stock) cannot be voided: the backend refuses with `UNFUNDED_REVERSAL`.
- A post needing more than one approval (price below cost, discount above the maximum, stock below zero) is refused when one approval token is given: the backend keeps one token per rule and the screen has one field.
- Starting a return from an invoice sends a fresh request id each time (the screen sends none), so each click makes a new return draft. A return line carries the item unit from the item record; the original invoice line number is not shown.
- A receipt is auto-allocated only: the screen has no allocation step. Its validation shows warnings and errors; the post is refused with the warning keys until the screen acknowledges them. The receipt's posted-by user and request id are not shown (the backend does not return them).
- `include_settled` on open items has no effect: the backend lists open items only. The ledger's brought-forward balance is a row with the type BALANCE and no document number.
- A cheque's received date and source number read blank (the backend row does not carry them). The cheque search query is the cheque number. The due filter applies to held cheques (received or post-dated) only, in the terms of the PDC register; a party filter needs the direction (receivable or payable cheques).
- GRN label quantities (slice 4 fix): the screens count label quantities in thousandths, as they count qty, but the backend counts whole labels (its default is the quantity rounded up). The bridge sent the thousandths as they were, so a GRN line's label count reached the backend 1000 times too large. The bridge now sends the rounded-up count and reads it back as thousandths.
- Labels: the backend keeps the price code and the barcode inside its renderer, so the bridge cannot give the screen a card per label; the sheet is the backend render. The render shows the printer's control codes as tokens (for example `<ESC>@`), as the GRN and invoice previews do. The print button sends no request id, so a retry after a lost reply makes and prints a second job. A preview or print needs a GRN with label quantities (otherwise `VALIDATION`).
- Print preview: the sample is the newest posted invoice or GRN, not the backend's built-in sample; a preview of a template is of a real document. A preview counts nothing and logs nothing. An SVG template (A4, A5) is refused: the screen shows text only. `printers_setup` gives no sample until a document is posted. The screen's template preview names the template (`template_id`, added to the UI request type), so the backend checks its printer kind.
- Supplier card and ledger: the bridge computes `overdue_days` for each open item from its due date and the ageing date, and takes the document date when there is no due date; the backend should return both. The ledger's date range is applied after the running balances are read (the backend has no range); its description column is blank (the backend line has none). A GRN row links to its GRN only when the GRN is one of the supplier's last 500 posted GRNs. The last payment and the items supplied have no backend read, so they stay empty.

**Verification:** unit tests in `ui/src/lib/api/bridge/` (transport, translation, coverage and fault tests) and `ui/src/lib/api/runtime.test.ts` run in `pnpm -C ui test`. A live run of the bridge against `sl-server` with the demo seed (a throw-away script outside the repo, run with `tsx`) passed: 47 checks in slice 1 (login and wrong PIN, session restore, reference data, item search and get and card, item create, update and deactivate, customer and supplier and mechanic reads, the duplicate-mobile warning, admin reads, the cashier's `FORBIDDEN`, logout) against the embedded build and the disk-served UI; 62 checks in slice 2 on a fresh seeded database, served from the disk-built UI (`--ui-dir`): stock on hand (filters, low-stock, FIFO value), item history with GRN numbers, valuation, GRN draft, validation with the invoice-total warning refused and then acknowledged, the duplicate-invoice warning, a replayed post that does not move stock again, posted stock and FIFO layers, parked draft resume, extra costs, line calculator, the GRN read, search and print, and NOT_FOUND. `sl-cli check` passed after the run. The browser (Playwright) check of the screens was not run in this slice. The browser (Playwright) check of the screens was not run in this slice.

**Slice 7 live check** (day summary, cash-up and backups): a throw-away script outside the repo (`/tmp/s7-live/live.mts`, run with `tsx` from `ui/`) drove the bridge over HTTP against `sl-server` on a fresh database (`sl-cli migrate`, then `sl-cli seed --profile demo --allow-demo-users`), with the UI bundle built and served from `ui/dist` (`--ui-dir`). 20 checks passed: the day summary for all users and for one user, and a cashier who sees only their own figures; a cash-up draft (11 denominations, expected cash 0); a cashier refused for another user's day (`FORBIDDEN`), a future day (`VALIDATION`) and a back-dated day (`FORBIDDEN`); a balanced cash-up posted with no approval, its replay returning the first result, and a second cash-up for the same day refused (`CONFLICT`); an over difference refused without a token (`APPROVAL_REQUIRED`), then posted with the manager's `sales.cash_up.approve` token (500 over, approved by the manager); a cashier's backup run (any user may run one, F20-FR-005); the owner's backup run (verified, SHA-256 of 64 hex digits, file on disk); the list newest first; verify passing, and verify failing with the file moved away and the failure stored, then the file restored; both backup files kept. The database after the run: the cash-up journal was Dr Cash in hand 500 and Cr Cash over/short 500, and `sl-cli check` passed (IC-1, IC-2, IC-8, audit chain, foreign keys, integrity). The server log held no error or warning. Gap: the live day summary had no sales, returns or receipts (the demo seed has no stock on hand), so the totals from sales, returns and receipts are checked by the Rust tests (`f06_fr_040_day_summary_totals_invoices_receipts_and_returns`), not live.

**Slice 6 convert fix live check** (a saved DRAFT converts from the UI): a throw-away script outside the repo (`/tmp`, run with `tsx` from `ui/`) drove the bridge over HTTP against `sl-server` on a fresh demo database (`sl-cli migrate` and `sl-cli seed --profile demo --allow-demo-users` on the data folder's `shop.db`, UI served from `ui/dist`). 19 checks passed: a saved quotation stays DRAFT with no number; convert of the DRAFT issues it (QT- number) and converts it, with an invoice draft returned and stock on hand unchanged; a second convert refused; an empty DRAFT refused with the issue error and left a DRAFT; a cancelled quotation refused; an expired quotation (back-dated) refused without re-price, its issue kept, and converted with re-price. `sl-cli check` passed. The server log held no error or warning.

**Slice 6 live check** (quotations and insurance claim bills): a throw-away script outside the repo (`/tmp`, run with `tsx` from `ui/`) ran against `sl-server` on a fresh database (`sl-cli migrate`, then `sl-cli seed --profile demo --allow-demo-users`), with the UI bundle served from disk (`--ui-dir`). 31 checks passed: the six quotation commands the bridge maps (new draft, validate, save, list, get, convert) through `HttpBridgeTransport`, with the issue step called on the backend because the bridge does not map it; the QT- and PF- numbers; the list, get and print; the convert to an invoice draft (it appears in the draft list, the count grows by one, stock on hand is unchanged, a converted quotation refuses a second convert); a partial conversion, a replay with the same request id (same invoice) and the rest converting; a cancelled quotation refusing conversion; F09 create, issue (INS-), search, get, print, cancel and the `from_invoice` refusal for an unposted invoice; a cashier may create a bill, a storekeeper is refused (`FORBIDDEN`) for bills and quotations. The journal and stock-movement counts did not change (both were zero, so this check is weak; the Rust tests cover the no-side-effect rule). `sl-cli check` passed (IC-1, IC-2, IC-8, audit chain, foreign keys, integrity). The server log held no error from the run. The expired-quotation re-price path was not run live (it needs a past validity date); the Rust tests cover it.

**Slice 4 live check** (payables, labels, printers and print preview): a throw-away script outside the repo (`/tmp`, run with `tsx`) drove the bridge over HTTP against `sl-server` on a fresh database (`sl-cli migrate`, then `sl-cli seed --profile demo --allow-demo-users`), with the UI bundle served from disk (`--ui-dir`). 39 checks passed: a GRN with label quantities (stock on hand); the label templates; a dot-matrix preview with both item codes and the two-label lines; one job for repeated previews; the start position; an A4 preview as an SVG page; a dot-matrix print (counted labels, a new output file) and a second print as a new job; a GRN with no labels refused; the printer profile and the shop-wide map set through the backend, then the printer set-up read back with the newest GRN as the sample; the template list; GRN previews (dot-matrix, a named template, the A4 refusal, the report refusal, the template not found); printing two copies of the GRN (copy numbers, the printed count, the print log); a printer test page; the OS printer list (not supported); a posted invoice and its print preview; the AP ledger (the GRN credit linked to its GRN, a cash payment as a debit, the date range); the supplier card (open item linked, overdue 0 on 45 days' terms, last GRN). `sl-cli check` passed (IC-1, IC-2, IC-8, audit chain, foreign keys). The server log held no error or warning. The label checks read the audit trail and the print-out folder directly.

**Slice 3 live check** (counter sales, returns, receipts, receivables and cheques): a throw-away script outside the repo (`/tmp`, run with `tsx`) drove the bridge over HTTP against `sl-server` on a fresh database (`sl-cli migrate`, then `sl-cli seed --profile demo --allow-demo-users`), with the UI bundle served from disk (`--ui-dir`). 59 checks passed: the GRN that put stock on hand; the draft replay; validation with the negative-stock warning; the post refused until acknowledged, then posted, with stock moved; the post replayed with the same request id (no second move); get by id and number, search, print; the void refused for an unfunded sale, and a funded sale voided with its stock returned; an on-account sale; a credit-limit warning refused then acknowledged; the return from that invoice (validated, posted on account, stock and balance moved); the receipt validated and posted (open items, ledger and ageing tie to the control account); a cheque receipt, the cheque search, a deposit through the backend, and the clear through the bridge; the two cheque actions the bridge refuses. `sl-cli check` passed (IC-1, IC-2, IC-8, audit chain, foreign keys). The server log held no error or warning. A cashier's void was refused with `FORBIDDEN`. The browser (Playwright) check of these screens was not run in this slice.

The desktop app (`storeline-desktop`) uses the same data-folder rule as `sl-server`, with one override: `STORELINE_DATA_DIR=<folder>` sets the folder (useful for a throw-away run). Its log is `logs/desktop.log.<date>` in that folder. A second launch focuses the running window and exits before it opens the database or writes a log (single instance; verified on Linux only, see §6). `sl-server` listens on `127.0.0.1:8787` and the Vite dev server proxies `/api` to it, so the two are same-origin. Data goes to `target/dev-data/` in dev builds. Release builds use `%ProgramData%\Storeline` on Windows and `$XDG_DATA_HOME/storeline` (else `~/.local/share/storeline`) on Linux, unless `--data-dir` is given. On Windows the installer grants the built-in Users group Modify rights on that folder (SEC-010, `src-tauri/windows/installer-hooks.nsh`): a file created by one Windows user is otherwise not writable by another. The grant is written by the installer and is not yet verified on a Windows PC (see §6). The server binds to `127.0.0.1` only; `--allow-lan` is the explicit opt-in for another address and runs plain HTTP until LAN mode (SEC-012) exists. Label output goes to `<data dir>/print-out` (`--print-out-dir`). Release archives and versioning: [tech-stack.md](tech-stack.md) §9 and [CONTRIBUTING.md](../../CONTRIBUTING.md).

## 3. Local data

| Path | Use |
|---|---|
| `%ProgramData%\Storeline\` | Installed app data. In dev builds, `target/dev-data/` is used instead so a developer never touches a real shop database |
| `legacy/` | Old system and data. Read-only; see [legacy/README.md](../../legacy/README.md) |
| `legacy/extracted/buddhika.db` | Old data converted to SQLite, for quick queries and for building realistic test fixtures |

Test fixtures built from legacy data must be anonymised (names, phones, addresses replaced) before they are committed.

## 6. Verification status (desktop shell, slice 8)

What is checked, and how. A row marked **not verified** needs a real Windows PC or a GitHub run before it counts as done.

| Check | Status | Evidence |
|---|---|---|
| Every contract command is a Tauri command, allowed by the generated capability; the permission list matches `sl-contract` | Verified on Linux | `cargo xtask check-tauri` (also in `cargo xtask ci` and the CI `desktop` job); a negative test showed it fails on an extra and a missing entry |
| Tauri invoke path: registration, session gate, token kept in Rust, login replaces the previous session on the server, `AUTH_REQUIRED` clears the stored token, panic detail logged under `error_id` | Verified on Linux | `cargo nextest run -p sl-adapter-tauri` (unit tests and the mock-runtime IPC tests) |
| Webview UI: restore uses `auth_session` (not a prototype helper) outside the mock; no `proto_*` call on Tauri or HTTP; prototype tools off in the desktop build | Verified on Linux | `pnpm -C ui test` (`client.test.ts`, `runtime.test.ts`, `session.svelte.test.ts`, `CredentialsForm.test.ts`) |
| Start-up under xvfb: opens the database, starts logging, `app_status` answered through the webview invoke (`smoke app_status ok`) | Verified on Linux | manual run of a debug build with `tauri/custom-protocol` under `dbus-run-session` and `xvfb-run`; the release job repeats it on GitHub (not yet run there) |
| Single instance: a second launch exits after about 1 s, leaves `shop.db` untouched, the first instance keeps running, and only one start-up line is logged | Verified on Linux | same manual run (second launch under the same D-Bus session) |
| Start-up failure (database cannot open): error logged, native message box shown | Partly verified | the error is logged and the process waits in the message box; dismissing the box was not automated (no `xdotool` here) |
| NSIS hook compiles (`makensis` 3.10, warnings as errors) | Verified (compile only) | compiled with the hook included and `NSIS_HOOK_POSTINSTALL` expanded; the NSIS binary on Linux needed a path shim to find its stubs |
| NSIS hook runs on a per-machine install: `%ProgramData%\Storeline` is created and `icacls` grants `BUILTIN\Users` Modify | **Not verified** | needs a Windows install as administrator. Expected: `icacls "C:\ProgramData\Storeline"` lists `BUILTIN\Users:(OI)(CI)(M)`, and a second Windows user can save data and open it |
| Single instance on Windows (named mutex and pipe in the plugin) | **Not verified** | needs two launches on Windows |
| Window: 1366 × 768 default, minimum 1024 × 600, fits the usable area of a 1366 × 768 screen | **Not verified** | needs a 1366 × 768 screen. The default is 1366 × 768 as specified, so the window is taller than the usable area (title bar and taskbar, about 70 px) and needs a resize or a maximise |
| Installers build: `.deb` (Linux) and NSIS (Windows, `tauri build --bundles nsis`) | **Not verified here** | the `desktop` job in `release.yml` builds both. The Windows bundle is built on `windows-latest` and has not run yet |
| Publish gating (pre-release with a failed desktop job publishes archives only; a tag needs the desktop job) | **Not verified** | the workflow YAML parses; the conditions need a GitHub run (a push to `main` with the desktop job failing, and a tag) |
| Authenticode signing | Not configured | the signing step runs only with the `WINDOWS_CODESIGN_PFX_*` secrets; without them the installer is unsigned |
| Vite dev server in Tauri mode binds `127.0.0.1` only; the default mode keeps Vite's host | Verified by reading the config | `ui/vite.config.ts`; the Playwright baseURL (`localhost`) is unchanged and its run was not repeated here |
