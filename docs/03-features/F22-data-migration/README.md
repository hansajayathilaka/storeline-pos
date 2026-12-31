# F22 — Data Import & Go-Live

## 1. Purpose
Bring master data and open balances from the current shop system into the new database accurately, prove it with a reconciliation report, keep a read-only archive of the old data, and switch over safely. Transaction history is not imported.

## 2. Actors
Owner (review and sign off), implementer (runs the import), Storekeeper and staff (opening stock count).

## 3. Source
The current system's data folder (fixed-length binary files). Numbers are little-endian (8-byte double, 4-byte single, 2-byte int, 4-byte long); text is CP437, padded with spaces or NULs; dates are `dd-mm-yy` (yy ≤ 50 → 20yy). The importer reads the original data files through a layout definition per file (field offsets and types kept as data).

## 4. What is imported

| Source file | Imported into | Rule |
|---|---|---|
| `COMPANY.DAT` | Company profile | address and phone entered by the Owner |
| `USER-MST.DAT` | Users | inactive, no passwords; Owner sets them up |
| `SET-CAT`, `SET-MAKE`, `SET-VBND`, `SET-VMOD`, `SET-COUN`, `SET-BANK` | Reference lists (F03) | plus values found only on items; possible duplicates listed |
| `STOCK.DAT` | Items, vehicle fitments, search index | code, description, part no., barcode, category, make, vehicle model, bin location, selling price, last cost, last supplier discount %, margin %, reorder level, preferred supplier. **Quantities are not imported** (opening stock comes from a physical count). |
| `AR-MST.DAT` | Customers | code, name, address, phone, credit limit. Unlabelled fields are not imported. |
| `AR-OS.DAT` (open, balance ≠ 0) | Customer open invoices (opening) | reconciled per customer |
| `PD-CQ.DAT` (pending) | Cheques in hand / post-dated | checked against the physical cheques |
| `AP-MST.DAT` | Suppliers | code, name, address, contact, phone. Old supplier discount fields and unlabelled fields are not imported. `SET-SUPP.DAT` is not read: despite its name, the old system fills it from the customer file. |
| Supplier-confirmed balances | One opening open item per supplier | entered and confirmed with each supplier |
| `SLSREP.DAT` | Mechanics (codes containing `-`); salespeople matched to users | |
| `SETUP-DR.DAT` | Ageing buckets setting | |
| Physical stock count | Opening stock count (F05) | |
| Owner-entered cash, bank balances and capital | Opening journal entry (F16) | |

Not imported (archive only): sales, returns, GRN, receipt, payment, quotation, insurance bill and stock movement history; counters; work/spool files; the empty accounting files.

Document numbering starts fresh in the new system (`INV-000001`, etc.).

## 5. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F22-FR-001 | `sl-cli import --source <data folder> --target <db> [--dry-run]`. The source folder is opened read-only and the import works on a copy. | M |
| F22-FR-002 | Every step is re-runnable on a fresh target. Each run is recorded in `import_runs` with the source file hashes. | M |
| F22-FR-003 | Clean-up: trim and upper-case codes; CP437 → UTF-8; strip box-drawing characters; parse dates (invalid → empty + issue); round money to cents; detect duplicate codes that differ only by case or spaces. | M |
| F22-FR-004 | **Issues list** (`import_issues`): severity, file, record no., field, value, problem, action taken. Examples: item with selling price 0, customer balance mismatch, bad date, unknown category, duplicate code or barcode. | M |
| F22-FR-005 | **Reconciliation report** (PDF/XLSX): records read vs imported per file; Σ customer open invoices vs old balances (per customer and total); Σ supplier opening balances; post-dated cheque total; items per category; opening journal entry. The Owner signs it off. | M |
| F22-FR-006 | **Archive**: a read-only copy of the complete old data folder plus a CSV export of every file (including history), stored under `%ProgramData%\Storeline\archive\`. | M |
| F22-FR-007 | **Archive viewer**: search old invoices and stock movements by number, item or customer from the CSV export. | S |
| F22-FR-008 | Opening stock is entered with an Opening stock count (F05) after the import; count sheets are printed by bin location from the imported items. | M |
| F22-FR-009 | The opening journal entry is generated from imported receivables, supplier balances, cheques in hand, the opening stock value and the Owner-entered cash, bank and capital; the difference goes to Opening balance equity. | M |
| F22-FR-010 | **CSV import for a new shop.** The masters import screen loads items, customers and suppliers from CSV files, and offers a template file for each. A file with any row error is refused whole, and every error names its row and problem. A clean file goes through the same preview and apply as the master data package. Refused once a sale, a goods received note or any stock movement is posted. Opening stock and balances are not in the CSV; they are entered as in F16-BR-014. | S |

### 5.1 CSV files (F22-FR-010)

One to three kinds of file can be chosen together. The screen recognises the kind from the headings; when more than one kind fits, the user chooses it. Headings ignore case, spaces and punctuation.

| File | Required columns | Optional columns |
|---|---|---|
| Items | Code, Description, Category, Unit, Selling price | Part no, Category code, Make, Unit allows decimals, Minimum price, Last cost, Margin %, Supplier discount %, Reorder level, Reorder qty, Supplier code, Barcode (several with `\|` between them), Bin location, Stock item, Active |
| Customers | Code, Name | Contact person, Address 1–3, City, Mobile, Phone, Email, Group, Credit limit, Credit days, On hold, Active |
| Suppliers | Code, Name | Short name, Address 1–3, City, Mobile, Phone, Terms days, Active |

- The company profile needs a business name before a CSV import. The import keeps the company profile as it is.
- A category or make that does not exist is created. A new unit also needs "Unit allows decimals".
- A supplier code on an item must be in a supplier file chosen at the same time.
- An unknown column is an error. A stock quantity or balance column is refused by name.
- Values are never guessed or cut: a description over 80 characters, a barcode the spreadsheet turned into a number such as `4.79E+12`, or an unclear number is an error.
- A record whose code already exists is overwritten, blank cells included. The CSV has no vehicle column, so vehicle fitments of an overwritten item are removed. A row that would make a customer inactive who has a balance or a held cheque is skipped and listed (F10-FR-005). The screen gives the number of such records and asks for confirmation.
- The size limit is 16 MB, as for the package.
- Keys on the import screen: `Alt+O` choose files, `Alt+C` check, `F5` import.

## 6. Go-live plan
1. **Trial imports** (at least 2) on copies of the data folder; fix issues; the Owner reviews duplicate lists and customer balances.
2. Ask each supplier to confirm their balance.
3. Train staff on a test database built from a trial import.
4. Optional **parallel run** for 1–2 weeks: a sample of documents entered on both systems; totals compared.
5. **Cut-off** (evening): last invoice on the old system; take a full copy of the data folder.
6. Final import → reconciliation report → Owner sign-off.
7. **Stock count** (same evening or before opening): count by bin location, enter as the Opening stock count, post.
8. Enter cash in hand, bank balances, verified post-dated cheques and confirmed supplier balances.
9. Post the opening journal entry; run integrity checks; take the first backup.
10. Go live next morning. The old system stays read-only for 3 months for look-ups, then is archived.

## 7. Data
`import_runs` (id, started_at, finished_at, source_path, source_hashes_json, mode TRIAL/FINAL, counts_json, status, user_id)
`import_issues` (run_id, severity, file, record_no, field, value, problem, action)

## 8. Acceptance criteria
- F22-AC-001 A trial import of the current data imports about 7,150 items, 164 customers, 135+ suppliers, the mechanics and 14 pending cheques; counts match the reconciliation report.
- F22-AC-002 Σ imported customer open invoices equals Σ old open balances exactly; per-customer differences are listed.
- F22-AC-003 The source files are byte-identical before and after the import (hash check).
- F22-AC-004 After go-live: the trial balance balances; Inventory = opening count value; Accounts receivable = Σ customer balances; Accounts payable = Σ supplier balances.
- F22-AC-005 An items CSV of 100 rows with one bad price imports nothing and names the bad row. After the row is corrected, the preview shows 100 new items and the import adds them.

## 9. Build status

Built in this slice: `sl-cli import` with dry run, trial and final runs, a read-only, hash-checked source, a single-transaction write with `import_runs` and `import_issues`, a Markdown reconciliation report, and the per-customer receivables check. Migration 0028 adds the `OPENING` and `OPENING_CREDIT` AR document types, the `OPENING` cheque source and an index on `import_issues`.

**Clean go-live (default, owner decision):** the import is masters-only. Items, categories, makes, vehicle brands and models, customers, suppliers and mechanics are imported; open customer items, pending post-dated cheques and supplier balances are **not** imported and are listed with their totals. The new system starts from the beginning. Permissive rules: duplicate codes are removed and listed; blank make, category and supplier, zero or invalid values and missing contact details are imported with a placeholder, 0 or blank and listed; reference values found only on items are created and case-insensitive duplicates merged. Every removed, skipped, auto-filled, created, merged or unconfirmed record is written to a missing-pieces CSV beside the report. `--include-opening` is the optional switch that also imports the open customer items and pending cheques (the `AR-OS` and `PD-CQ` rows of §4). Sales history, quantities and supplier balances are never imported. The F22-AC-001 counts hold (7,151 items read, 7,142 imported: only the 9 duplicate codes removed; 164 customers; 190 suppliers; 24 mechanics). F22-AC-002 does not apply to the clean go-live; with `--include-opening` it holds except for the items the report lists as skipped.

Differences from this spec, pending owner decision: the build reads the decoded database, not the raw `.DAT` files (§3); cheques with a blank bank or cheque number are skipped and listed; the clean go-live leaves customer and supplier balances out of the import (the report and CSV hold the figures), and they are entered by hand as notes and bills to account 3900 (F16-BR-014). Not built: users, the CSV archive and viewer (FR-006, FR-007), the opening journal (FR-009), PDF/XLSX reports. Operating guide: [production-seeding.md](../../04-plan/production-seeding.md).

**Master data package and app import (build status):** `sl-cli export-masters` writes a masters-only `storeline-seed` v1 package from the decoded extract (read-only source, hash-checked, validated before success). The Owner loads it through `masters_import_preview` and `masters_import_apply` (permission `masters.import`, one transaction, idempotent by request id, audited, refused once a sale, a goods received note or any stock movement is posted). The Settings → Import master data screen runs the check, then the import. Mapping adjustments (text cut to 80 characters, reorder levels rounded to whole units, negative prices clamped, unknown fitment brands dropped) are listed in the export report. Opening balances, history and PDC are still not imported. See [production-seeding.md](../../04-plan/production-seeding.md) §9.
