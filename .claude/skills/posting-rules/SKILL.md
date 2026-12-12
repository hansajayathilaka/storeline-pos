---
name: posting-rules
description: Rules for any Storeline code that posts a business document - invoices, returns, GRNs, receipts, payments, cheques, adjustments, commission, journals. Covers the single transaction, number allocation, FIFO stock, sub-ledgers, GL journal, audit, voids and integrity checks. Use before writing or reviewing posting code.
---

# Posting a document

Every post is one `UnitOfWork` transaction (`BEGIN IMMEDIATE`). Either everything below commits, or nothing does.

## Order inside the transaction
1. **Idempotency:** if `client_request_id` already exists, return the stored result and stop.
2. **Re-validate** on the server: permissions, open accounting period, business date (no future dates except cheque dates; back-dating needs `documents.backdate`), price floor, approvals, unacknowledged warnings.
3. **Allocate the number** from `NumberSeries` (gap-free because it is inside the transaction).
4. **Write the document** (header, lines, tenders) with snapshots of names, descriptions and prices; status `POSTED`.
5. **Stock** through the inventory service only: movements are append-only; issues consume FIFO cost layers oldest first; receipts create layers. Negative stock is allowed after an acknowledged warning (D6).
6. **Sub-ledgers:** customer/supplier open items and ledger entries, cheques (F11), commission (F15), tax lines (F17, only when enabled).
7. **GL journal** via `GlPoster`: build from the posting template in the feature spec's "Posting transaction" section. The entry must balance; control accounts (receivables, payables, inventory, commission payable) move with their sub-ledgers.
8. **Audit** record via `AuditSink`.
9. **Commit.** Printing happens after commit; a print failure never undoes a posting.

## Never
- `UPDATE` or `DELETE` a posted document, stock movement or journal line. Corrections are new documents (return, credit/debit note, reversing journal).
- Compute stock on hand or balances only in memory and save them; cached balances are updated in the same transaction and must equal the ledgers.
- Use floats. FIFO cost uses 4 extra decimals internally and rounds to cents when posted.

## Void (same day, with permission)
Creates reversing stock movements, sub-ledger entries and a reversing journal; the number stays used; status `VOID` with reason, user and approval.

## Prove it
Service test per document type: post → assert stock, FIFO layers, sub-ledger, journal lines, number, audit; then assert IC-1…IC-8. Also: failure mid-post leaves nothing; repeat with same `client_request_id` returns the same document; void restores every balance.
