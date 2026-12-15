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
| `sales.cash_up.approve` (cash-up difference) | ✔ | ✔ | | | |
| `sales.return.create` | ✔ | ✔ | ✔ | | |
| `sales.return.without_invoice` | ✔ | ✔ | | | |
| `sales.quotation.*` | ✔ | ✔ | ✔ | | |
| `sales.insurance_bill.*` | ✔ | ✔ | ✔ | | |
| `sales.reprint` | ✔ | ✔ | ✔ | | ✔ |
| `items.view_cost` | ✔ | ✔ | | ✔ | ✔ |
| `items.edit` | ✔ | ✔ | | ✔ | |
| `items.edit_price` | ✔ | ✔ | | | |
| `stock.receive` (GRN, purchase return) | ✔ | ✔ | | ✔ | |
| `stock.count` | ✔ | ✔ | | ✔ | |
| `stock.adjust.approve` | ✔ | ✔ | | | |
| `labels.print` | ✔ | ✔ | ✔ | ✔ | |
| `customers.edit` | ✔ | ✔ | ◐ create | | ✔ |
| `receivables.receipt` | ✔ | ✔ | ✔ | | ✔ |
| `receivables.adjust` | ✔ | ✔ | | | ✔ |
| `cheques.manage` (deposit, clear, return) | ✔ | ✔ | | | ✔ |
| `suppliers.edit` | ✔ | ✔ | | ✔ | ✔ |
| `payables.payment` / `payables.adjust` | ✔ | ✔ | | | ✔ |
| `mechanics.manage` / `commission.pay` | ✔ | ✔ | | | ✔ |
| `gl.voucher` / `gl.journal` | ✔ | | | | ✔ |
| `gl.period.close` | ✔ | | | | ✔ |
| `gl.year.close` | ✔ | | | | |
| `documents.backdate` | ✔ | ✔ | | | ✔ |
| `reports.sales` | ✔ | ✔ | ◐ own day | | ✔ |
| `reports.profit` | ✔ | ✔ | | | ✔ |
| `reports.export` | ✔ | ✔ | | | ✔ |
| `settings.*`, `users.*`, `roles.*` | ✔ | | | | |
| `backup.run` | ✔ | ✔ | ✔ | ✔ | ✔ |
| `backup.restore` | ✔ | | | | |
| `audit.view` | ✔ | | | | |

A limited (◐) entry is its own permission: `customers.create` and `reports.sales.own_day`. The full permission includes the limited one, so every role with `customers.edit` also holds `customers.create`, and every role with `reports.sales` also holds `reports.sales.own_day`. A wildcard such as `settings.*` grants every permission that starts with `settings.`.

## 3. Supervisor approval (override)

Some actions need approval: a price below cost, a return without an invoice, early deposit of a cheque and similar. For these, a user who holds the permission enters their code and PIN plus a reason in a dialog. The cashier stays logged in. The action is recorded with the approver's name (F21).
