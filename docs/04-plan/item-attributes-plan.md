# Implementation Plan: Item Attributes (Make, Category, Vehicle)

**Status:** planned, not started. **Specs:** [F03](../03-features/F03-reference-data/README.md), [F04](../03-features/F04-items-catalogue/README.md).

## 1. Goal

The item search popup filters by vehicle, but the item form cannot set one. After this work:

- Makes, Categories and Vehicles each have a maintenance screen.
- An item takes any number of vehicles, on create and on edit.
- The item form, item list and search popup use the same lists and the same wording.

"Vehicle" on screen is a *fitment* in the data: brand + model, all models of a brand, or universal. The tables already exist.

## 2. Decisions

| # | Decision |
|---|---|
| 1 | One Vehicles screen holds brands and models. There is no separate Brands screen. |
| 2 | Vehicles are multi-select on the item form. The search filters stay single-select. |
| 3 | The permission for all three screens is the existing `items.edit`. No new permission. |
| 4 | Overlapping vehicles are collapsed by the backend (F04-BR-006), not refused. |
| 5 | Moving a model to another brand re-brands its fitments (F03-BR-004). Merging across brands stays refused (F03-BR-003). |

## 3. Current state and gaps

| Gap | Where | Slice |
|---|---|---|
| G1 `items_update` cannot change fitments | `crates/sl-contract/src/items.rs` | 1 |
| G2 Make cannot be cleared | `sl-contract/src/items.rs`, `ui/src/lib/api/bridge/translate-master.ts` | 1, 2 |
| G3 Fitments are not checked: wrong brand, repeats and overlaps are accepted | `crates/sl-app/src/items.rs` | 1 |
| G4 Make, category and vehicle changes are missing from the audit diff | `crates/sl-app/src/items.rs` | 1 |
| G5 No way to reactivate a list entry, and its name stays taken | `crates/sl-app/src/refdata.rs` | 1 |
| G6 Changing a model's brand leaves the old brand on its fitments | `crates/sl-infra-sqlite/src/repo/refdata.rs` | 1 |
| G7 A repeated category short code gives only a generic conflict message | `crates/sl-app/src/refdata.rs` | 1 |
| G8 Vehicles are joined with spaces, unreadable for several vehicles | `crates/sl-infra-sqlite/src/repo/items.rs` | 1 |
| G9 The bridge sends `fitments: []` on every create | `translate-master.ts` | 2 |
| G10 Only `refdata_list` is wired to the UI | `ui/src/lib/api/contract/commands.ts`, `bridge/routes.ts` | 2 |
| G11 Lists are cached until sign-out | `bridge/refs.ts` | 2 |
| G12 The UI gets names without ids; a vehicle is matched by model name only | `bridge/routes.ts`, `contract/master.ts` | 2 |
| G13 An item whose make or category was deactivated cannot be edited at all: the form resends the name and the bridge accepts active names only | `bridge/routes.ts` (`items_update`) | 2 |
| G14 No maintenance screens | `ui/src/screens/`, `ui/src/lib/shell/menu.ts` | 3 |
| G15 No vehicle field on create; read-only on the card; make is free text | `ui/src/screens/f04-items/` | 4 |

## 4. Slices

Build in order. Each slice ends with its tests green and is one commit or pull request.

### Slice 1: Backend

**Domain** (`sl-domain/src/item_rules.rs`)
- A pure function that normalises a list of vehicles per F04-BR-006 and keeps the chosen order (F04-BR-009).

**Contract** (`sl-contract`)

| Change | Detail |
|---|---|
| `ItemUpdateRequest.fitments` | `Option<Vec<ItemFitmentInput>>`. Absent = unchanged; `[]` = remove all; a list = replace all. |
| `ItemUpdateRequest.clear_make` | `bool`, default false. Together with `make_id` it is a `VALIDATION` error. |
| `refdata_reactivate` | `RefdataKeyRequest` → `RefEntry`. Add to the `COMMANDS` list after `refdata_deactivate`. |

**Services** (`sl-app`)
- `items_create` and `items_update` share one check: the make, category, brands and models exist; a model matches its brand (a missing brand is filled in from the model); an entry not already on the item must be active (F04-BR-007, F04-BR-008).
- `items_update`: write the fitments in the same transaction. A change to vehicles alone must still raise `row_version` and write the audit entry. Today `ItemRepo::update` does nothing when no column changed.
- Audit: add make, category and vehicles, as display text, to the item diff.
- `refdata_reactivate`: same shape as deactivate, audit action `refdata.reactivated`.
- `check_duplicates`: also compare the category short code; return `field: "short_code"` and the existing entry.
- `refdata_update` on a model with a new brand: update the fitments, refresh search, record the number changed.

**Infrastructure** (`sl-infra-sqlite`)
- `vehicles_sql()`: the format in F04-FR-018, in saved order. Leave the text in `fts.rs` as it is; it is for matching only.
- Migration `0044_item_fitments_unique.sql`: delete exact repeats (keep the lowest id), then add a unique index on item, universal flag, `COALESCE(brand, 0)` and `COALESCE(model, 0)`. Add its line to `CHECKSUMS`, list it in `migrations.rs`, and update the schema version (43 → 44) asserted in `sl-infra-sqlite/tests/schema.rs` and `sl-cli/tests/cli.rs`.
- Check that `sl-cli seed`, the legacy import and the masters import cannot insert a repeated fitment, which the index would now reject.

Finish with `cargo xtask codegen`.

**Tests**

| Test | Covers |
|---|---|
| `f04_br_006_…` (domain unit tests) | repeats, Universal, all models, order |
| `f04_br_007_…`, `f04_br_008_…`, `f04_br_010_…` | service rules |
| `f04_ac_007_…` to `f04_ac_011_…` | update, unchanged, collapse, inactive make, clear make |
| `f03_ac_004_…`, `f03_ac_005_…`, `f03_ac_008_…`, `f03_ac_009_…` | reactivate, brand move, short code, permission |
| stale `row_version` on a vehicles-only update | concurrency |
| migration from version 43 with repeated fitments | 0044 |

### Slice 2: Bridge, UI contract and mock

**UI contract** (`ui/src/lib/api/contract/`)

| Type | Change |
|---|---|
| `RefData` | `makes`, `categories` and `vehicle_models` carry `id`; add `vehicle_brands`; models carry `brand_id`. Active entries only, and no models of an inactive brand (F03-BR-006). |
| `Item` | add `make_id`, `category_id`; `Fitment` carries `brand_id` and `model_id` |
| `ItemsCreateRequest`, `ItemsUpdateRequest` | `make_id`, `category_id` and `fitments` replace the names. On update, all three are sent only when changed. |
| `ItemsSearchRequest` | `category_id`, `make_id`, `vehicle_model_id`, `vehicle_brand_id` replace the names |
| New commands | `refdata_entries` (one list with inactive entries, for the maintenance screens; maps to backend `refdata_list`), `refdata_create`, `refdata_update`, `refdata_deactivate`, `refdata_reactivate`, `refdata_delete`, `refdata_merge`, `refdata_usage` |

**Bridge**
- Map the commands above and pass the ids through.
- `RefCache`: drop the cached lists after every successful `refdata_*` write (F03-FR-009). A brand write also drops the models.
- `client_request_id` for a create is made once per dialog and reused on retry.

**Callers to adapt** to the new `RefData` shape: `ItemListScreen`, `ItemCardScreen`, `ItemSearchModal`, `InventoryScreen`, `StockCountScreen`. The last two may keep sending names, because make and category names are unique.

**Mock:** the same commands and shapes in `mock/handlers/` and `mock/seed/refdata.ts`.

**Tests:** bridge tests for create, update and search with ids, F03-AC-007 at bridge level (a write, then `refdata_list` reloads), F04-AC-012, and `coverage.test.ts`.

### Slice 3: Maintenance screens

New folder `ui/src/screens/f03-refdata/`:

| File | Content |
|---|---|
| `RefListScreen.svelte` | Shared table, search, inactive switch and actions; used by Makes and Categories |
| `VehiclesScreen.svelte` | Brand and model panes built from the same parts |
| `RefEntryDialog.svelte` | Add and edit for every kind; also used by quick-add in slice 4 |
| `RefMergeDialog.svelte` | Choose the target, show the usage, confirm |
| `refdata.state.svelte.ts`, `refdata.keys.ts` | State and keys per F03 §6 |

- Register `refdata.makes`, `refdata.categories` and `refdata.vehicles` in `screens/index.ts`, and add them to the Stock module in `menu.ts` with permission `items.edit`. The command palette takes them from the menu.
- A `DUPLICATE` conflict whose existing entry is inactive offers **Reactivate** (F03-BR-007).
- Offer only same-brand models as targets when merging models.
- All text through `t()`.

**Tests:** component tests with the mock transport for each action by keyboard (F03-AC-010), the reactivate offer (F03-AC-004), a refused delete of an entry in use (F03-AC-002), and the menu hidden for a cashier (F03-AC-009).

### Slice 4: Item form, card and search

- New shared component `ui/src/lib/components/MultiSelect.svelte`, behaving as in [ui-guidelines](../02-architecture/ui-guidelines.md) §3.
- New `VehiclePicker.svelte` in `f04-items/`: options are Universal, then for each brand "all models" and its models. It applies F04-BR-006 on screen for immediate feedback; the backend result is what is shown after saving.
- Create dialog: make becomes a pick-list; add Vehicles.
- Item card, General tab: make as a pick-list with a blank choice; add Vehicles. An inactive make, category or vehicle already on the item is still shown, marked inactive. Rename the "Fitments & equivalents" tab to "Equivalents".
- Quick-add for make, category and vehicle opens `RefEntryDialog` over the form (F03-FR-006). The vehicle dialog can create the brand as well.
- Item list and search popup: filter by id; the vehicle filter lists "all models" of each brand and each model.

**Tests:** component tests for the multi-select keys (F04-AC-013), create with two vehicles, an unchanged save that sends no vehicles (F04-AC-008), quick-add that keeps the typed form, and the filters.

### Slice 5: End-to-end and closing

- `ui/e2e-real/specs/02-masters.spec.ts`: add a brand and model on the Vehicles screen → create an item with that vehicle and a second one → in a new invoice, `F3`, filter by each and find it (F04-AC-006) → remove one on the card → it is no longer found by that one.
- Run the existing keyboard sweep over the three new screens at 1366×728.
- Update [dev-environment.md](dev-environment.md) (wired commands) and replace the planned note in [roadmap.md](roadmap.md) with the built status.
- `cargo xtask ci` and `pnpm -C ui e2e:real`.

## 5. Risks

| Risk | Handling |
|---|---|
| UI bundle: the last recorded build is 569.6 KB against a 575 KB limit, and this adds three screens and a component | Share one list screen and one dialog. Measure at the end of slices 3 and 4. If it goes over, raise the limit in `check-budget.mjs` and architecture §5 with the measured figure, and ask the owner to confirm. |
| The id change in slice 2 touches five screens | Do it as one slice; type checking finds every caller. |
| The unique index rejects data that loads today | Migration 0044 removes repeats first; slice 1 checks every importer. |
| Labels print the first model only | Unchanged; the chosen order decides which one (F04-BR-009). |

## 6. Not included

- Screen for countries, units and banks (F03-FR-001 still requires it).
- Reactivating a deactivated *item*, and clearing its minimum price or preferred supplier.
- Editing equivalents and barcodes on the item card.
- Using the item code suggestion (F04-FR-002) on the form.
- Refreshing lists changed on another PC in LAN mode; that PC sees them after its next sign-in.

## 7. Done when

- F03-AC-001 to F03-AC-010 and F04-AC-001 to F04-AC-013 pass as automated tests.
- `cargo xtask ci` and the real-backend browser suite are green.
- The documents listed in slice 5 match what was built.
