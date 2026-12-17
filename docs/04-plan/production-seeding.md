# Production seeding (F22 import)

How to load the shop's master data into a new Storeline database with `sl-cli import`. The rules are in [F22](../03-features/F22-data-migration/README.md). This guide covers running it, the clean go-live default, and the missing-pieces list the owner works through.

## 0. The go-live mode

**The default is a clean go-live: masters only.** The run imports:

- items (with fitments), categories, makes, vehicle brands and models;
- customers, suppliers (including the legacy supplier list), mechanics.

It does **not** import any balance or history: no open customer items, no post-dated cheques, no supplier balances, no sales, no stock quantities. The new system starts from the beginning. Opening stock comes from a physical count (F05).

Balances are not lost. Every one is listed in the report and in the missing-pieces CSV with its amount, so the owner can decide how each is handled. **Note:** this build has no screen or command to enter an opening customer or supplier balance by hand, so the figures are a record to work from, not something the app can post. If the owner needs them in the system, use the optional `--include-opening` run (section 2), which imports the open customer items and pending cheques.

`--include-opening` is optional. It is for a run that must bring the customer open items and pending post-dated cheques across. Supplier balances are never imported.

## 1. Safety first

- **Never commit `legacy/`.** It holds real customer and supplier personal data and is git-ignored. Do not paste its contents into issues, docs, tests or logs. Reports, CSVs and databases built from it stay outside the repository.
- **The source is read-only.** The importer opens it read-only, hashes it before and after reading, and refuses to write if the bytes changed. The hashes are recorded in the report.
- **Work on a copy.** Before a final run, copy the shop's data folder and point the importer at the copy.
- **Target must be new.** A real run refuses any target that already holds master data, documents or receivables. It never migrates a target that holds data.
- **Back up before the final run.** A real run that upgrades an existing target first takes a backup in `<target folder>/backups`. Keep your own copy of the target as well.

## 2. Commands

```bash
# Plan only (clean go-live): reads the source, writes nothing to the target.
# Writes the report and the missing-pieces CSV next to it.
sl-cli import --source <copy of the data folder> --dry-run \
  --report /path/outside/repo/import-report.md

# Trial import into a new database (clean go-live, mode TRIAL, the default).
sl-cli import --source <copy of the data folder> \
  --target /path/outside/repo/trial.db --report /path/outside/repo/trial-report.md

# Final import at cut-off (clean go-live, mode FINAL).
sl-cli import --source <copy of the data folder> \
  --target /path/to/storeline.db --final --report /path/to/final-report.md

# Optional: also import open customer items and pending post-dated cheques.
sl-cli import --source <copy of the data folder> \
  --target /path/to/storeline.db --final --include-opening --report /path/to/final-report.md
```

| Option | Default | Meaning |
|---|---|---|
| `--source` | `legacy/extracted/buddhika.db` | The decoded legacy database, or a folder that contains `buddhika.db`. |
| `--target` | none | New database file. Required unless `--dry-run`. |
| `--dry-run` | off | Plan and report without creating or changing the target. |
| `--final` | off (TRIAL) | Record the run as FINAL in `import_runs`. |
| `--include-opening` | off (clean go-live) | Also import open customer items (`AR-OS`) and pending post-dated cheques (`PD-CQ`). Supplier balances are never imported. |
| `--company-name` | `Buddhika Motors` | Company profile name. |
| `--report` | `<target>.import-report.md` | Markdown reconciliation report. The missing-pieces CSV is written next to it with a `.csv` extension (for the default, `<target>.import-report.csv`). For a dry run, both are written only if `--report` is given. |

A run prints a table (records read, imported, missing, to check), the balance mode, the money totals, the missing-pieces counts, the issue counts, the target and report paths, and the integrity result.

With `--include-opening`, a clean integrity result is not expected until the opening journal entry is posted: IC-3 (receivables against the sub-ledger) reports the imported receivables as a difference. This is the documented state of an opening import.

## 3. The report and the missing-pieces CSV

### 3.1 Report (Markdown)

- Mode and balance mode (clean or included), source file hashes before and after, and the line "Source unchanged".
- A summary: missing records, records to check, issues, and the balances not imported.
- Records read, imported, missing and to check, per legacy file.
- Money: customer open balances (legacy, imported, not imported), pending cheques.
- Duplicates removed and merged, one row each, with the code and the record kept.
- Missing and to-check pieces, counted by kind and outcome.
- Customer open balances per customer (the figures to work from in the clean go-live).
- Supplier balances per supplier, for confirmation.
- Items per category, and every issue.

### 3.2 Missing-pieces CSV

One row per record the owner may need to act on. Columns:

| Column | Meaning |
|---|---|
| `kind` | Item, Customer, Supplier, Mechanic, Category, Make, Vehicle brand, Vehicle model, Customer open item, Post-dated cheque, Supplier balance. |
| `outcome` | What the importer did (see the table below). |
| `missing` | `yes` when the record is not in the new database (removed, skipped or not imported). `no` when it was imported and needs a check. |
| `source_file` | The legacy file (`STOCK.DAT`, `AR-MST.DAT`, `supplier_list`, ...). |
| `record_no` | The legacy record number, to find the row in the legacy system. |
| `code` | The cleaned code or name of the record. |
| `field` | The field concerned. |
| `reason` | Why. |
| `action` | What to do. |

| Outcome | Missing? | Meaning |
|---|---|---|
| Removed (duplicate) | yes | The same cleaned code as an earlier record. The earlier record is kept. |
| Skipped | yes | Not imported: the code cannot be used or the data is unusable. |
| Not imported (clean go-live) | yes | A customer open item or pending cheque, not imported because the run is clean. The amount is in the reason. |
| Skipped (--include-opening) | yes | Not imported even with `--include-opening`, for example a customer not in the master. |
| Listed, not imported | yes | A supplier balance, listed for confirmation. |
| Merged (same name) | no | Differs from an existing entry only by case, spaces or punctuation: merged into it. |
| Created | no | Not in a reference list, created from a legacy record (for example a make found only on items, or a supplier from the supplier list). Check the spelling or delete it. |
| Auto-filled | no | A placeholder or default was used (`UNKNOWN` make, `UNCATEGORISED` category, `NOCODE-<record>` item code, the code as a name). |
| Set to 0 | no | A blank, negative or invalid value was set to 0. |
| Imported at 0 | no | A zero price or cost: imported as 0 and must be entered. |
| Left blank | no | A missing supplier, phone, address or other reference, imported blank. |
| Imported (check) | no | Imported as given, but needs a look (for example a cost above the price, a description cut to 80 characters, an inactive or undashed mechanic code). |

**How to work through the CSV**

1. Open the CSV in a spreadsheet and sort or filter by `missing`, then by `kind`.
2. Fix each kind in its own screen, then re-check it in the item, customer, supplier or mechanic list:
   - **Item**: F04 (item catalogue). Set the make, category, supplier and prices; delete or merge the removed duplicates' data that you need.
   - **Customer**: the customer master. Add the phone, address or name where the record needs them.
   - **Supplier**: the supplier master. Confirm each supplier from the list is real; delete the ones you do not use.
   - **Mechanic**: F15 (mechanics). Confirm the code is a mechanic or garage; set the commission scheme; deactivate the ones that are not.
   - **Customer open item** (clean go-live): the report's customer table gives the amount per customer. Decide with the owner how each balance is recorded (see section 6).
   - **Post-dated cheque** (clean go-live): take the details from the physical cheque (F11).
   - **Supplier balance**: confirm each balance with the supplier before it is recorded (section 6).
3. Keep the CSV and the report with the go-live papers. They are the record of what was not carried across.

Never edit the legacy data to fix a row. Fix the Storeline record.

## 4. What is imported

| Legacy source | Storeline | Rule |
|---|---|---|
| Stock (`STOCK.DAT`) | Items, fitments, equivalents | Codes cleaned (upper case, `/` and spaces to `-` where the code kind requires). Duplicate codes after cleaning: the first record is kept and the others are **removed** and listed. A blank code gets the placeholder `NOCODE-<record>`. Blank make → `UNKNOWN`; blank category → `UNCATEGORISED`; blank supplier or a supplier not in the master → left blank (listed). Zero price or cost → 0 (listed). Negative or invalid price, cost, margin, discount or reorder level → 0 (listed). Prices in cents (half up); discount and margin in basis points; reorder level in thousandths. Descriptions over 80 characters are cut to 80 (listed). Blank part number and rack are imported blank (not listed). **Quantities are not imported.** |
| Categories (`SET-CAT`), makes, vehicle brands and models (`SET-VMOD` and item fields) | Reference lists | Merged case-insensitively; the kept spelling is used and merges are listed. Values found only on items are created (listed). Generic brands (`NONE`, `ALL MODEL*`) are universal and not created. |
| Customers (`AR-MST`) | Customers | All rows. Duplicate codes after cleaning: first kept, others removed (listed). Blank name → the code is used (listed). No phone, mobile or address → left blank (listed). Credit limit from the legacy field (negative → 0, listed). Credit days from the legacy period. Fax, discount group and sales/receipt totals are not stored. |
| Suppliers (`AP-MST`) | Suppliers | All rows. Duplicate codes: first kept, others removed (listed). Blank name → the code is used (listed). No phone or address → left blank (listed). |
| Legacy supplier list (`supplier_list`, when present) | Suppliers | A row whose code or name is already in the master is merged (listed). Any other row is created as a supplier (listed) so you can check it. |
| Supplier open items (`AP-OS`) for a supplier not in the master | Suppliers | Created so the balance can be confirmed (listed). |
| Sales reps (`SLSREP`) | Mechanics | Every rep with a usable code is imported as a mechanic. Codes without a dash and inactive reps are listed to check. Blank names → the code (listed). No user accounts are created. Commission schemes are not set (F15). |
| Open customer items (`AR-OS`) | Opening receivables | **Clean go-live: not imported** (listed, with per-customer totals in the report). With `--include-opening`: imported as `OPENING` / `OPENING_CREDIT`, reconciled per customer. |
| Post-dated cheques (`PD-CQ`, pending) | Cheques in hand | **Clean go-live: not imported** (listed). With `--include-opening`: imported when the customer is in the master, the due date is valid, the bank is recorded and the cheque number is real; others are listed. |
| Supplier open items (`AP-OS`) | Listed per supplier | **Never imported.** Listed for confirmation. |

**Not imported (archive only):** sales, returns, GRN, receipt, payment, quotation, insurance bill and stock movement history; item price history; quantities (opening stock comes from a physical count); users; the GL opening journal (the owner enters it); supplier balances.

## 5. Known gaps and checks

- **Duplicates removed**: 9 item codes in the current extract. Check each pair in the report's duplicate table before deleting anything; the kept record is the first one.
- **Balances**: in the clean go-live the open customer items, pending cheques and supplier balances are not in the new system. The report has the figures.
- **Supplier list**: entries created from `supplier_list` have no balance and no contact details. Check each one is a supplier you still use.
- **Mechanics**: codes without a dash are imported because they may be mechanics; check them in F15.
- **Integrity check IC-3** (receivables control against the sub-ledger) reports differences only after `--include-opening`, until the opening journal entry is posted.
- **Equivalent codes**: an `equal_to` value that is not an item code in the import is kept in the issues only.

## 6. Next steps after the import

1. Review the report and the missing-pieces CSV with the owner; fix each row (section 3.2) or record the decision.
2. Physical stock count by bin location; enter it as the opening stock count (F05). Stock quantities are not imported.
3. Decide how each customer open balance is carried forward (the report lists them per customer). Enter them with the owner's approval; if the owner wants them in the system, the optional `--include-opening` run is the only automated route in this build.
4. Confirm each supplier balance with the supplier; record it as the owner decides.
5. Enter cash in hand, bank balances and capital; post the opening journal entry (F16).
6. Run the integrity checks (`sl-cli check`). Without `--include-opening`, IC-3 should pass; with it, IC-3 passes after the opening journal entry is posted.
7. Take the first backup.

## 7. Rerunning and resetting

- A rerun into the same target is **refused** and nothing is written.
- To start again, stop using the target, delete the database file (and its `-wal`/`-shm` files) and any report or CSV you no longer need, then run the import again. Only delete a target you created for this import.
- Re-running a dry run is always safe: it never writes to the target.

## 8. Known limits of this build

- The importer reads the **decoded** database (`buddhika.db`), not the raw `.DAT` files. The raw layout reader in F22 §3 is not built.
- Reports are Markdown and CSV only (no PDF or XLSX).
- There is no command or screen to enter an opening customer or supplier balance by hand. The clean go-live therefore leaves those balances out of the system; the report and CSV hold the figures.
- The app's Import screen loads masters only (section 9). The package carries no gzip, no opening balances and no unit or bank data beyond the app's defaults; legacy unit data is absent, so units default to PCS and barcodes are blank.
- The CSV archive of the old data folder (F22-FR-006) and the archive viewer (F22-FR-007) are not built.
- F22-AC-001 (counts): items, customers, suppliers and mechanics match the source, with only the true duplicate item codes removed. F22-AC-002 (receivables equal the legacy total) does not apply to the clean go-live, which carries no receivables; with `--include-opening` it holds except for the customer items that are listed as skipped (unknown customer).

## 9. Master data package for the app's Import screen

Owners who cannot run `sl-cli` can load the masters from the app. The package is the same masters-only set as section 0, in a JSON file.

**Step 1: write the package (run by the developer, outside the repo).**

```
cargo run -p sl-cli -- export-masters --source <extract.db> --output <folder>/masters.json --report <folder>/masters-report.md
```

- The source is opened read-only and its hash is checked before and after the run. Nothing is written to it.
- The file is validated with the same rules as the importer, then read back before the command reports success.
- The report lists the counts, the legacy totals, the values that were adjusted to fit the new rules, the rows left out, and the names of the masters the source does not hold (for example units and banks, which come from the app's defaults).
- Keep the package and the report outside the repo. Real customer and supplier data must never be committed or sent anywhere.

**Step 2: import it in the app (owner only).** Open **Settings → Import master data** (permission `masters.import`, held by the Owner only).

1. Choose the `.json` file. Files over 16 MB, and files that are not a Storeline master data file, are refused before they are sent.
2. Select **Check file**. The screen shows the counts that would be added and any problems. **Import into this database** is enabled only after a clean check.
3. Select **Import into this database**. The whole package is written in one transaction, with one audit entry (`masters.imported`) and one import run row. Nothing is written if any part fails.

**Rules.**

- The import only adds or updates master data. Existing company details are kept.
- A repeat import of the same file changes nothing and reports every row as unchanged. Replaying the same request id returns the first result and writes nothing.
- The import is refused once the database holds any posted document (a sale, purchase, stock movement and so on). The screen then says why and offers no import. Import into a fresh database.
- Only the Owner may import.

**Format.** `storeline-seed` version 1 (`fixtures/seed/schema.json`). Six fields are optional and were added for the import: supplier address lines 1 to 3 and phone, and customer contact person and email. Older files without them still load. Gzip is not supported: the file is plain JSON.

**Verified (this build).** The package generated from the shop's extract (about 3.4 MB) was imported into a new database through `sl-server` (preview, apply, a replay with the same request id, and a second import with a new request id). Counts matched the package, the second import changed nothing, and `sl-cli check` passed. The screen's flow is covered by `ui/e2e-real/specs/00-masters-import.spec.ts` (import) and `99-masters-import-refused.spec.ts` (refusal after a posted document).
