# Non-Functional Requirements

## Performance (reference PC: 4 cores, 8 GB RAM, SSD, Windows 10)

| ID | Requirement | Pri |
|---|---|---|
| NFR-PER-001 | Item search returns the first 50 matches in ≤ 100 ms with 20,000 items. | M |
| NFR-PER-002 | A 20-line invoice (stock, FIFO, receivables, GL, commission) posts in ≤ 300 ms. | M |
| NFR-PER-003 | Cold start to the login screen in ≤ 3 s. | S |
| NFR-PER-004 | Any standard report over one year shows its first page in ≤ 3 s. | S |
| NFR-PER-005 | Sized for 20,000 items, 50,000 invoices a year and 10 years of data online. | M |

## Reliability and data integrity

| ID | Requirement | Pri |
|---|---|---|
| NFR-REL-001 | Every business event is atomic: one DB transaction. | M |
| NFR-REL-002 | Integrity checks IC-1…IC-8 run on demand and nightly; failures shown on the dashboard. | M |
| NFR-REL-003 | A repeated submission (double click, retry) never creates two documents. | M |
| NFR-REL-004 | Automatic daily backup plus a backup on app close; each one verified; rotation 7 daily / 4 weekly / 12 monthly. | M |
| NFR-REL-005 | Restoring the latest backup takes ≤ 5 min; a test restore can be run from the UI. | M |
| NFR-REL-006 | Schema upgrade takes a backup first and rolls back if it fails. | M |
| NFR-REL-007 | No hard limits on record counts (64-bit ids, paged queries). | M |

## Usability

| ID | Requirement | Pri |
|---|---|---|
| NFR-USA-001 | Every function works with the keyboard alone. | M |
| NFR-USA-002 | Counter screen usable at 1366×768. | M |
| NFR-USA-003 | Consistent keys across screens: `F5` save/post, `Esc` cancel/back, `F3` item search, `F9` calculator, `Enter` next field. | M |
| NFR-USA-004 | Confirmations default to the safe answer. | M |
| NFR-USA-005 | Error messages say what is wrong and how to fix it. | M |
| NFR-USA-006 | All UI text kept in translation files (English in v1). | M |

## Portability and maintainability

| ID | Requirement | Pri |
|---|---|---|
| NFR-POR-001 | Windows 10/11 x64 installer from the Tauri bundler. | M |
| NFR-POR-002 | Core crates build and pass tests on Windows and Linux. | S |
| NFR-MNT-001 | The domain crate does not depend on Tauri, SQLite or the UI. | M |
| NFR-MNT-002 | ≥ 80 % line coverage on the domain crate; every business rule has a named test. | S |
| NFR-MNT-003 | Auto-update via the Tauri updater: optional, off by default. | C |

## Localisation

| ID | Requirement |
|---|---|
| NFR-LOC-001 | Currency LKR, shown as `Rs 1,234.50`. |
| NFR-LOC-002 | Dates shown as `dd-mm-yyyy`. Date input accepts `ddmmyy`, `dd-mm-yy`, `dd-mm-yyyy`, `t` (today), `+n`/`-n` (days). |
| NFR-LOC-003 | Time zone Asia/Colombo for display; UTC stored. |
| NFR-LOC-004 | Sri Lankan phone number format check (warning only). |
