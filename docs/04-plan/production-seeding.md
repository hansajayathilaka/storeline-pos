# Production seeding (F22 import)

How to load the shop's master data and open balances into a new Storeline database with `sl-cli import`. The rules are in [F22](../03-features/F22-data-migration/README.md). This guide covers running it.

## 1. Safety first

- **Never commit `legacy/`.** It holds real customer and supplier personal data and is git-ignored. Do not paste its contents into issues, docs, tests or logs. Reports and databases built from it stay outside the repository.
- **The source is read-only.** The importer opens it read-only, hashes it before and after reading, and refuses to write if the bytes changed. The hashes are recorded in the report.
- **Work on a copy.** Before a final run, copy the shop's data folder and point the importer at the copy.
- **Target must be new.** A real run refuses any target that already holds master data, documents or receivables. It never migrates a target that holds data.
- **Back up before the final run.** A real run that upgrades an existing target first takes a backup in `<target folder>/backups`. Keep your own copy of the target as well.

## 2. Commands

```bash
# Plan only: reads the source, writes nothing to the target, writes the report.
sl-cli import --source legacy/extracted/buddhika.db --dry-run --report /path/outside/repo/dry-run.md

# Trial import into a new database (mode TRIAL, the default).
sl-cli import --source <copy of the data> --target /path/outside/repo/trial.db

# Final import at cut-off (mode FINAL).
sl-cli import --source <copy of the data> --target /path/to/storeline.db --final --report /path/to/final-report.md
```

| Option | Default | Meaning |
|---|---|---|
| `--source` | `legacy/extracted/buddhika.db` | The decoded legacy database, or a folder that contains `buddhika.db`. |
| `--target` | none | New database file. Required unless `--dry-run`. |
| `--dry-run` | off | Plan and report without creating or changing the target. |
| `--final` | off (TRIAL) | Record the run as FINAL in `import_runs`. |
| `--company-name` | `Buddhika Motors` | Company profile name. |
| `--report` | `<target>.import-report.md` | Where the Markdown reconciliation report is written. For a dry run, the report is written only if this is given. |

A real run prints a summary table (records read vs imported, customer and cheque totals, issue counts), the target and report paths, and the integrity result.

## 3. The report

The report is Markdown and contains:

- source file hashes before and after the read, and the line "Source unchanged";
- records read vs imported for each table;
- money totals: legacy vs imported customer open balances, with the skipped amount, and post-dated cheques;
- a per-customer reconciliation of opening receivables;
- the list of supplier open balances (listed for owner confirmation, not imported);
- items per category;
- the issue summary and the full issue list (severity, file, record number, problem, action).

The report is generated from the same plan that is written, so it describes what was stored.

## 4. What is imported

| Legacy source | Storeline | Notes |
|---|---|---|
| Stock (`STOCK`) | Items, fitments, equivalents | Codes cleaned (upper case, `/` and spaces to `-`). Duplicate codes after cleaning: the first record is kept and the rest are listed as errors. Prices in cents (half up); discount and margin in basis points; reorder level in thousandths (negatives become 0). Quantities are **not** imported. |
| Categories, makes, vehicle brands and models | Reference lists | Merged by name; values found only on items are added and listed as info. Generic brands (`NONE`, `ALL MODEL*`) are universal and not created. |
| Customers (`AR-MST`) | Customers | Name, address, phone, e-mail, contact person, credit days from the legacy period. Fax, discount group and sales/receipt totals are not stored. |
| Suppliers (`AP-MST`) | Suppliers | Name, address, phone. Fax not stored. |
| Sales reps (`SLSREP`) with `-` in the code | Mechanics | Commission scheme is not set; set it in F15. |
| Open customer items (`AR-OS`, flag 1, balance ≠ 0) | Opening receivables (`OPENING` and `OPENING_CREDIT` entries in the AR ledger) | Reconciled per customer. Due date = document date + 30 days (the default). Negative balances (returns) are imported as credits with no due date. Invalid dates fall back to the import date (warning). |
| Post-dated cheques (`PD-CQ`, status P) | Cheques in hand (source `OPENING`, status PDC) | Imported only when the customer is in the master, the due date is valid, the bank is recorded and the cheque number is a real number. Others are listed as errors. |

**Not imported:** sales, returns, GRN, receipt, payment, quotation, insurance bill and stock movement history; item price history; quantities (opening stock comes from a physical count); users; the GL opening journal (the owner enters it); supplier balances (listed for confirmation only).

## 5. Known gaps in the first run

- **Open items for customers not in the master** are skipped and shown as errors. The report shows the skipped total.
- **Cheques with a blank bank or no cheque number** are skipped and shown as errors. The owner must decide whether to enter them by hand.
- **Integrity check IC-3** (receivables control vs sub-ledger) reports differences after the import. This is expected until the opening journal entry is posted (step 9 below).

## 6. Next steps after the import

1. Review every error and warning in the report with the owner; fix the source data or enter the missing records by hand.
2. Physical stock count by bin location; enter it as the opening stock count (F05). Stock is not imported from the legacy system.
3. Confirm supplier balances with each supplier; enter them as opening open items.
4. Enter cash in hand, bank balances and capital; post the opening journal entry (F16).
5. Run the integrity checks (`sl-cli check`); IC-3 should now pass.
6. Take the first backup.

## 7. Rerunning and resetting

- A rerun into the same target is **refused** and nothing is written.
- To start again, stop using the target, delete the database file (and its `-wal`/`-shm` files) and any report you no longer need, then run the import again. Only delete a target you created for this import.
- Re-running a dry run is always safe: it never writes to the target.

## 8. Known limits of this build

- The importer reads the **decoded** database (`buddhika.db`), not the raw `.DAT` files. The raw layout reader in F22 §3 is not built.
- Reports are Markdown only (no PDF or XLSX).
- The CSV archive of the old data folder (F22-FR-006) and the archive viewer (F22-FR-007) are not built.
- F22-AC-002 asks for the imported receivables to equal the legacy total exactly. Customers missing from the master are skipped, so the first run differs by the skipped amount. The owner must decide whether to add those customers.
