# Storeline POS & Accounts — Requirements Specification

Final requirements for **Storeline**, a point-of-sale, inventory and accounting system for retail and trade shops. The first deployment is a motorcycle and three-wheeler spare-parts shop in Sri Lanka.

**Stack:** Rust core (independent of the UI shell) · Svelte 5 + Vite + TypeScript UI · Tauri 2 desktop shell · SQLite.

## Structure

| Folder | Content |
|---|---|
| `01-overview/` | Scope, users and roles, glossary |
| `02-architecture/` | Rules shared by every feature: architecture, data conventions, data model, security, non-functional requirements, UI |
| `03-features/` | One folder per feature. Each `README.md` is the full spec for that feature |
| `04-plan/` | How it gets built: tech stack, delivery roadmap, development environment |

### Overview and architecture

| File | Content |
|---|---|
| [vision-and-scope.md](01-overview/vision-and-scope.md) | Goals, scope, release plan, product decisions |
| [users-and-roles.md](01-overview/users-and-roles.md) | Actors, default roles, permission matrix |
| [glossary.md](01-overview/glossary.md) | Terms |
| [architecture.md](02-architecture/architecture.md) | Crates, layers, Tauri adapter, transport, deployment modes |
| [data-conventions.md](02-architecture/data-conventions.md) | Money, quantity, dates, numbering, document life cycle |
| [data-model-overview.md](02-architecture/data-model-overview.md) | Tables, owning features, relationships, integrity checks |
| [non-functional-requirements.md](02-architecture/non-functional-requirements.md) | Performance, reliability, usability, portability |
| [security.md](02-architecture/security.md) | Authentication, permissions, audit, privacy |
| [ui-guidelines.md](02-architecture/ui-guidelines.md) | Keyboard-first rules, shortcuts, components |

### Plan

| File | Content |
|---|---|
| [tech-stack.md](04-plan/tech-stack.md) | Every tool and library, repository layout, testing, printing, spikes |
| [roadmap.md](04-plan/roadmap.md) | Milestones M0–M6, go-live checklist, open questions |
| [new-shop-setup.md](04-plan/new-shop-setup.md) | Setting up Storeline for a new shop, step by step, with known limits |
| [production-seeding.md](04-plan/production-seeding.md) | Loading master data from the first shop's old system |
| [dev-environment.md](04-plan/dev-environment.md) | Toolchain install, everyday commands, local data |
| [backend-m0-m2-plan.md](04-plan/backend-m0-m2-plan.md) | Implementation plan of the backend for milestones M0–M2 |
| [item-attributes-plan.md](04-plan/item-attributes-plan.md) | Implementation plan: Makes, Categories and Vehicles screens, and multi-select vehicles on items |
| [ui-prototype.md](04-plan/ui-prototype.md) | Browser-only UI prototype on mock data, built before M0 for owner and staff feedback |

### Features

| ID | Feature | Release |
|---|---|---|
| [F01](03-features/F01-users-auth-roles/README.md) | Users, login, roles & permissions | v1 |
| [F02](03-features/F02-company-settings/README.md) | Company profile & system settings | v1 |
| [F03](03-features/F03-reference-data/README.md) | Reference lists | v1 |
| [F04](03-features/F04-items-catalogue/README.md) | Item catalogue, barcodes, search | v1 |
| [F05](03-features/F05-inventory-ledger/README.md) | Inventory ledger, FIFO costing, stock count, adjustments | v1 |
| [F06](03-features/F06-sales-invoicing/README.md) | Counter sales (POS invoicing) | v1 |
| [F07](03-features/F07-sales-returns/README.md) | Sales returns | v1 |
| [F08](03-features/F08-quotations/README.md) | Quotations & proforma invoices | v1 |
| [F09](03-features/F09-insurance-bills/README.md) | Insurance claim bills | v1 |
| [F10](03-features/F10-customers-receivables/README.md) | Customers & receivables | v1 |
| [F11](03-features/F11-cheques/README.md) | Cheque management | v1 |
| [F12](03-features/F12-suppliers-payables/README.md) | Suppliers & payables | v1 |
| [F13](03-features/F13-purchasing-grn/README.md) | Goods receiving, pricing, purchase returns | v1 |
| [F14](03-features/F14-price-tags-labels/README.md) | Price tags & barcode labels | v1 |
| [F15](03-features/F15-mechanics-commission/README.md) | Mechanics & commission | v1 |
| [F16](03-features/F16-general-ledger/README.md) | General ledger, cash & bank, financial statements | v1 |
| [F17](03-features/F17-tax/README.md) | Tax (VAT-ready, off by default) | v1 (off) |
| [F18](03-features/F18-reports/README.md) | Reports & dashboard | v1 |
| [F19](03-features/F19-printing-documents/README.md) | Printing & document templates | v1 |
| [F20](03-features/F20-backup-maintenance/README.md) | Backup, restore, maintenance | v1 |
| [F21](03-features/F21-audit-log/README.md) | Audit trail | v1 |
| [F22](03-features/F22-data-migration/README.md) | Data import & go-live | v1 (one-off) |

## Conventions

- IDs: `Fnn-FR-nnn` functional requirement, `Fnn-BR-nnn` business rule, `Fnn-AC-nnn` acceptance criterion, `NFR-xxx-nnn` non-functional, `SEC-nnn` security.
- Priority (MoSCoW): **M** must, **S** should, **C** could, **W** won't in v1.
- "Setting `x.y`" refers to the settings catalogue in F02. Behaviour marked *configurable* has a default that the owner can change without a code change.
