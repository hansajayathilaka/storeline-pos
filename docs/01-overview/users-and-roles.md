# Users and Roles

## 1. Actors

| Actor | Description |
|---|---|
| Owner | Full rights; approves overrides; sees cost and profit. |
| Manager | Senior staff acting for the owner. |
| Cashier | Counter: invoices, returns, quotations, customer receipts. |
| Storekeeper | Goods receiving, labels, stock counts, item maintenance. |
| Accountant | Ledger, payments, bank reconciliation, statements, period close. |
| Mechanic | Not a user. Brings customers; may earn commission (F15). |
| System | Scheduled jobs: backups, cheque-due alerts, integrity checks. |

## 2. Default roles and permissions

Roles are configurable (F01). Seed matrix — ✔ allowed, ◐ limited (noted), blank denied:

| Permission | Owner | Manager | Cashier | Storekeeper | Accountant |
|---|:-:|:-:|:-:|:-:|:-:|
| `sales.invoice.create` | ✔ | ✔ | ✔ | | |
| `sales.invoice.price_below_cost` | ✔ | ✔ | | | |
| `sales.invoice.void` | ✔ | ✔ | | | |
| `sales.invoice.discount_above_max` (invoice discount above `sales.max_invoice_discount_pct` without approval) | ✔ | ✔ | | | |
| `sales.draft.view_all` (see every cashier's drafts) | ✔ | ✔ | | | |
| `sales.cash_up.approve` (cash-up difference) | ✔ | ✔ | | | |
| `sales.return.create` | ✔ | ✔ | ✔ | | |
| `sales.return.without_invoice` | ✔ | ✔ | | | |
| `sales.quotation.*` | ✔ | ✔ | ✔ | | |
| `sales.insurance_bill.*` | ✔ | ✔ | ✔ | | |
| `sales.reprint` | ✔ | ✔ | ✔ | | ✔ |
| `items.view_cost` | ✔ | ✔ | | ✔ | ✔ |
| `items.edit` | ✔ | ✔ | | ✔ | |
| `items.edit_price` | ✔ | ✔ | | | |
| `items.last_cost.approve` (approve a manual last-cost change) | ✔ | | | | |
| `stock.receive` (GRN, purchase return) | ✔ | ✔ | | ✔ | |
| `stock.receive.post` (post a GRN or a purchase return) | ✔ | ✔ | | | |
| `stock.receive.reverse` (reverse a posted GRN) | ✔ | ✔ | | | |
| `stock.count` (start, enter and cancel a count; posting needs `stock.adjust.approve`) | ✔ | ✔ | | ✔ | |
| `stock.adjust.approve` (post a stock adjustment or a stock count; approve a negative-stock return or adjustment under BLOCK) | ✔ | ✔ | | | |
| `stock.adjust` (draft a stock adjustment) | ✔ | ✔ | | ✔ | |
| `stock.view` (stock card, valuation, integrity check) | ✔ | ✔ | | ✔ | ✔ |
| `stock.opening.approve` (repeat an opening count; Owner-only) | ✔ | | | | |
| `labels.print` | ✔ | ✔ | ✔ | ✔ | |
| `customers.edit` | ✔ | ✔ | ◐ create | | ✔ |
| `receivables.receipt` | ✔ | ✔ | ✔ | | ✔ |
| `receivables.adjust` | ✔ | ✔ | | | ✔ |
| `receivables.write_off` (bulk write-off of small balances, F10-FR-031) | ✔ | ✔ | | | |
| `receivables.receipt.reverse` (reverse a receipt not yet cleared by a cheque deposit, F10-FR-026) | ✔ | ✔ | | | |
| `receivables.receipt.discount` (settlement discount on a receipt, F10-FR-023) | ✔ | ✔ | | | |
| `cheques.manage` (deposit, clear, return) | ✔ | ✔ | | | ✔ |
| `suppliers.edit` | ✔ | ✔ | | ✔ | ✔ |
| `payables.payment` / `payables.adjust` (post supplier payments and adjustments; view supplier balances) | ✔ | ✔ | | | ✔ |
| `mechanics.manage` / `commission.pay` | ✔ | ✔ | | | ✔ |
| `commission.schemes` (create and edit commission schemes) | ✔ | | | | |
| `gl.voucher` / `gl.journal` | ✔ | | | | ✔ |
| `gl.view` (ledger, trial balance, reports, day book) | ✔ | | | | ✔ |
| `gl.period.close` | ✔ | | | | ✔ |
| `gl.period.reopen` | ✔ | | | | |
| `gl.accounts.manage` (chart of accounts, posting map, bank and cash accounts, fiscal periods) | ✔ | | | | |
| `gl.bank.reconcile` (cash book, bank book, bank reconciliation) | ✔ | ✔ | | | ✔ |
| `gl.year.close` | ✔ | | | | |
| `documents.backdate` (date a document before today; a future date is never allowed) | ✔ | ✔ | | | ✔ |
| `reports.sales` | ✔ | ✔ | ◐ own day | | ✔ |
| `reports.profit` | ✔ | ✔ | | | ✔ |
| `reports.export` | ✔ | ✔ | | | ✔ |
| `settings.*`, `users.*`, `roles.*` | ✔ | | | | |
| `backup.run` | ✔ | ✔ | ✔ | ✔ | ✔ |
| `backup.restore` | ✔ | | | | |
| `integrity.run` (integrity report, F20) | ✔ | ✔ | | | |
| `maintenance.run` (maintenance, F20) | ✔ | | | | |
| `audit.view` | ✔ | | | | |
| `masters.import` (import the legacy master-data package from the UI, F22) | ✔ | | | | |

A limited (◐) entry is its own permission: `customers.create` and `reports.sales.own_day`. The full permission includes the limited one, so every role with `customers.edit` also holds `customers.create`, and every role with `reports.sales` also holds `reports.sales.own_day`. A wildcard such as `settings.*` grants every permission that starts with `settings.`. The permissions marked ✔ in the Owner column alone (`items.last_cost.approve`, `stock.opening.approve`, `gl.year.close`, `gl.period.reopen`, `gl.accounts.manage`, `backup.restore`, `masters.import`, `audit.view`) and the Owner-only wildcards are held by the Owner role only: a custom role cannot be given them by name or through a wildcard (F01-BR-005).

Granting is limited to what the grantor holds: only an Owner assigns the Owner role or changes an Owner account, and a user who edits roles or assigns roles cannot give a role or user a permission they do not hold themselves.

## 3. Supervisor approval (override)

Some actions need approval: a price below cost, a return without an invoice, early deposit of a cheque and similar. For these, a user who holds the permission enters their code and PIN plus a reason in a dialog. The cashier stays logged in. The action is recorded with the approver's name (F21). The approver is never the requester, and an approval is valid only for the user who asked for it.
