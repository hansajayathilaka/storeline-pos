# Vision and Scope

## 1. Business context

The first shop to use Storeline sells spare parts, lubricants and accessories for motorcycles and three-wheelers (mainly Bajaj). It runs one counter and one store. Most sales are cash; a small number of customers buy on credit. Local mechanics and garages bring in customers. Purchases come on credit from about 130 suppliers. The catalogue holds about 7,000 items.

## 2. Vision

A fast, keyboard-first desktop POS and accounting system. Every sale, purchase, payment and stock movement is recorded once, completely and correctly. Stock, customer and supplier balances and the general ledger always agree with each other.

Storeline is not tied to one trade. The vehicle, mechanic and insurance parts are modules that a shop can switch off (F02 §4.1), so other retail and trade shops can use the same system. Each shop has its own installation and database.

## 3. Goals

| # | Goal | Measure |
|---|---|---|
| G1 | Fast counter sales | 5-line cash invoice entered and printed in ≤ 30 s; item search < 100 ms on 20,000 items |
| G2 | Reliable stock | On-hand always equals the sum of movements; stock-take variance report |
| G3 | Reliable money | Customer and supplier balances equal their ledgers; trial balance always balances |
| G4 | Know the profit | Gross profit per invoice, item, category and period using FIFO cost |
| G5 | Controlled access | Per-user login, roles, supervisor approvals, full audit trail |
| G6 | No data loss | Automatic, verified, rotated backups; one-step restore |
| G7 | Maintainable | Rust core with no UI dependency; typed API contract; domain rules covered by tests |

## 4. Product decisions

| # | Decision |
|---|---|
| D1 | Runs on a single PC (embedded database). An optional LAN mode, with one PC acting as server, is part of the design and can be switched on later. |
| D2 | Tax engine built in, **off** by default. One number series per document type. Posted documents cannot be changed. |
| D3 | Full double-entry general ledger, posted automatically from every document. |
| D4 | Data import covers master data and open balances only. Old transaction history is not imported. |
| D5 | Opening stock comes from a physical stock count at go-live. |
| D6 | Negative stock: the system **warns** and allows the sale. |
| D7 | Credit limit: the system **warns** only. |
| D8 | Inventory costing method: **FIFO**. |
| D9 | v1 includes barcodes, barcode labels and mechanic commission. Purchase orders and a Sinhala UI are not in v1. |
| D10 | Printers: dot-matrix (text mode), 80 mm thermal, A4/A5 and PDF. |
| D11 | Quotations/proforma invoices, insurance claim bills, post-dated cheques and price tags with coded prices are included. |
| D12 | Special prices or discounts for mechanics/garages and customer groups are **disabled** at launch; the owner can turn them on later (setting `pricing.group_discounts_enabled`). |
| D13 | UI: Svelte 5 + Vite + TypeScript. |

## 5. Scope

### In scope (v1)
Users and roles; company settings; reference lists; item catalogue with barcodes; inventory ledger with FIFO, stock count and adjustments; counter invoicing (cash, cheque, card/bank transfer, credit, mixed); sales returns; quotations and proforma invoices; insurance claim bills; customers and receivables (receipts, advances, credit/debit notes, statements, ageing); cheque management (post-dated, deposit, clearing, returned, issued); suppliers and payables (payments, credit notes); goods receiving with margin-based pricing; purchase returns; price tags and barcode labels; mechanics and commission; general ledger with cash and bank books, bank reconciliation, period and year close, trial balance, profit and loss, balance sheet; tax engine (off); reports with print, PDF, XLSX and CSV output; printing on dot-matrix, thermal and A4/A5 printers; backup and restore; audit trail; data import and go-live; module switches for shops outside the vehicle trade; CSV import of items, customers and suppliers for a new shop.

### Out of scope (v1)
Purchase orders · multiple stores or locations · Sinhala UI (all text is UTF-8 and translatable) · historical transaction import · e-commerce, SMS and mobile app · payroll · loyalty points.

## 6. Release plan

| Phase | Features |
|---|---|
| P0 Foundation | Architecture skeleton, F01, F02, F03, F20, F21 |
| P1 Stock & purchasing | F04, F05, F13, F14 |
| P2 Sales | F06, F07, F08, F09, F19 |
| P3 Customers & suppliers | F10, F11, F12, F15 |
| P4 Accounts & reports | F16, F17, F18 |
| P5 Go-live | F22 trial imports, stock count, cut-over |

## 7. Constraints
- Windows 10/11 x64. Works fully offline.
- One shop, one stock location. Currency LKR.
- Every function must be usable with the keyboard alone.
