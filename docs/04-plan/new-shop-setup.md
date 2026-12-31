# Setting up a new shop

For the person who sets up Storeline in a shop that starts with an empty database. Follow the steps in order: the CSV import (step 7) is refused once any stock or sales document is posted.

The first shop, which moves from an old system, uses [production-seeding.md](production-seeding.md) for its master data and this guide for the rest.

## Before you start

Have these ready:

- a Windows 10 or 11 (64-bit) PC, and the exact Windows names of its printers;
- the shop's name, address, phone numbers and registration numbers;
- the staff list, with the role of each person;
- lists of items, customers and suppliers, in a spreadsheet if possible;
- what each customer owes, what the shop owes each supplier, and the cash and bank balances on the start date;
- a USB drive or a network folder for backups.

## Steps

### 1. Install
Run the Storeline installer on the PC, then open Storeline. An empty database shows only the set-up screen.

### 2. Create the Owner and choose the business type
1. Enter the Owner's user code, name, password and PIN.
2. Choose the business type (F01-FR-012):
   - **Vehicle parts shop**: vehicles, mechanics and insurance bills are on.
   - **General retail**: all three are off.
3. Write down the one-time recovery code and keep it away from the PC. It is the way back in if the Owner forgets the password.

### 3. Company profile
Open **Settings › Company profile**. Enter the name, address, phones, registration numbers, tagline and document footer. They print on every document.

### 4. Settings
Open **Settings › Settings** and check:

- **Shop type**: the vehicles, mechanics and insurance modules. A module can be switched on or off later ([F02 §4.1](../03-features/F02-company-settings/README.md)).
- **Selling rules**: price floor, largest discount, rounding, and the policies for negative stock and credit limits.
- **Default days**: customer credit days, supplier terms, and how long a quotation is valid.
- **Fiscal year start month**. Set it before the first posting. The default is April.
- **Tax** is off by default. Read [F17](../03-features/F17-tax/README.md) before switching it on.

Then:

- open **Settings › Number series** and set the prefixes and next numbers;
- open **Accounts › Chart of accounts** and rename the sales accounts 4000 and 4010 to suit the trade;
- open **Accounts › Bank and cash accounts** and add each bank account (`F6`).

### 5. Printers
Open **Settings › Printers and templates**.

1. `Alt+P` adds a printer. Choose the kind and type the Windows printer name exactly as Windows shows it.
2. Press **Test page** and check the paper.
3. `Alt+D` sets the printer and the number of copies for each document type.

### 6. Users and roles
Open **Settings › Users** and add each person (`Ins`) with a role, a password and a PIN. The standard roles are Owner, Manager, Cashier, Storekeeper and Accountant. To make another, open **Settings › Roles and permissions** and press `Ins`. Give nobody the Owner's login.

### 7. Import items, customers and suppliers
Only the Owner can do this. Open **Settings › Import master data**.

1. Save the templates for items, customers and suppliers. Each has one example row; delete it.
2. Fill them in a spreadsheet and save each as CSV (UTF-8). Do not add stock quantities or balances. The columns are listed in [F22 §5.1](../03-features/F22-data-migration/README.md).
3. Format the barcode and phone columns as text, or the spreadsheet may shorten long numbers.
4. Press `Alt+O` and choose the files. If items name a supplier code, choose the supplier file at the same time.
5. Press **Check file**. If any row has an error, nothing is imported. Correct the rows on the list and choose the files again.
6. Read the preview, then import. A record whose code already exists is overwritten, blank cells included, and loses its vehicle fitments.

A small shop can type its records instead: `Ins` on the customer and supplier lists, and the new item form.

### 8. Opening stock
Count the shelves, then open **Stock › Opening stock count**.

1. `F3` adds an item. Enter the counted quantity and the unit cost. The cost starts at the item's last cost.
2. `F4` saves the counts, `F6` shows the variance.
3. `F8` posts. This needs the `stock.adjust.approve` permission.

Posting puts the stock value into Inventory and account 3900 "Opening balance equity".

### 9. Opening balances
Every opening balance uses account **3900 Opening balance equity** (F16-BR-014).

| Balance | How to enter it |
|---|---|
| A customer owes the shop | Customer card, `Alt+N`, kind Debit, account 3900 |
| The shop owes a customer | Customer card, `Alt+N`, kind Credit, account 3900 |
| The shop owes a supplier | Supplier card, `Alt+B`, account 3900; one bill per open invoice, or one for the total |
| A supplier owes the shop | Supplier card, `Alt+N`, kind Credit, account 3900 |
| Cash and bank | **Accounts › General journal**: debit the cash or bank account, credit 3900 |

- A customer note is dated on the day it is entered, so its due date counts from that day. Write the original invoice number and date in the description.
- A supplier bill can carry an earlier date if the user has `documents.backdate`.
- When everything is entered, open the trial balance. Move the balance of 3900 to 3000 Capital with a general journal.

Check that the total of the customer balances equals account 1200, and the total of the supplier balances equals account 2000.

### 10. Backup
Open **Settings › Backup and restore**. Set a second backup folder on the USB drive or the network, run a backup and verify it. See [F20](../03-features/F20-backup-maintenance/README.md).

### 11. Test sale
1. Sell one item for cash and print the invoice.
2. Check that the stock went down by one.
3. Void the invoice on the same day and check that the stock came back. The invoice stays in the history as VOID, and its number is not used again.
4. Sign in as a cashier and check that costs and settings are hidden.

The shop is ready to open.

## Known limits

| Limit | What to do |
|---|---|
| The currency is LKR and the time zone is Sri Lanka's. Neither can be changed. | Storeline does not suit a shop outside Sri Lanka. |
| Backups are not encrypted or compressed. | Keep the backup drive locked away. |
| Windows printer names are typed by hand; there is no list to choose from. | Copy the name from the Windows printer settings. |
| A4 and A5 documents are saved as PDF files, not sent to the printer. | Open the PDF and print it from the viewer. |
| Sinhala and Tamil text prints as `?` on PDF documents, and logos do not print on them. | Use English text for names and footers that print. |
| Bank statements cannot be imported from CSV. | Tick the lines by hand in the bank reconciliation. |
| Receipts and supplier payments settle the oldest items first; the screens do not let the user choose the items. | None on the screens. |
| The posting map has no screen, so the direct bank postings for sales and receipts are not mapped. | Card money goes to account 1040. When it reaches the bank, record it with a general journal: debit the bank account, credit 1040. |
| The tax invoice layout has not been checked against the current VAT gazette format. | Ask the shop's accountant to check a sample before switching tax on. |
| The Windows installer and direct printing have not been checked on real shop hardware. | Test on the shop's PC and printers before opening day. |
