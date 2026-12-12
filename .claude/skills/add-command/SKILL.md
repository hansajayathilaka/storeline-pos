---
name: add-command
description: Add or change a Storeline backend command end to end - DTOs in sl-contract, the command list, the sl-app service method, the Tauri and HTTP adapters, TypeScript codegen and the UI client. Use whenever the UI needs a new call into the backend or a request/response shape changes.
---

# Add a backend command

## Naming
`<area>_<entity>_<action>` in snake_case: `sales_invoice_create`, `sales_invoice_validate`, `items_search`, `customers_get`. Use the name listed in the feature spec's "Backend commands" section; if it is not listed, add it there (via `edit-spec`).

## Steps
1. **Contract** (`crates/sl-contract/src/<area>.rs`)
   - `XxxRequest` / `XxxResponse` structs with `#[derive(Serialize, Deserialize, TS)]` and `#[ts(export)]`.
   - Every `i64` field (money cents, qty thousandths, ids) gets `#[ts(type = "number")]`.
   - Enums serialise as strings (`#[serde(rename_all = "SCREAMING_SNAKE_CASE")]`) so TS gets a string union.
   - Create/post requests include `client_request_id: Uuid` and, if the use case has warnings, `acknowledged_warnings: Vec<WarningCode>`.
   - Add the command to the `COMMANDS` list.
2. **Service** (`crates/sl-app`): method `fn xxx(&self, session: &Session, req: XxxRequest) -> Result<XxxResponse, AppError>`.
   - First line: permission check.
   - Writes: one `UnitOfWork`; idempotency lookup by `client_request_id` before doing anything.
   - Warnings: a separate `*_validate` command returns `warnings[]`; the write command re-checks and refuses unacknowledged warnings.
3. **Errors:** map `AppError` to `ApiError { code, message, details }`. Use an existing code where one fits (`VALIDATION`, `FORBIDDEN`, `CONFLICT`, `NOT_FOUND`, `PERIOD_CLOSED`, …). A new code goes in `sl-contract` and the UI message catalogue.
4. **Adapters:** both are generated from the `COMMANDS` list by the shared macro. Do not hand-write a command in only one adapter. Adapters contain no logic.
5. **Codegen:** `cargo xtask codegen` → `ui/src/lib/api/generated/`. Add the method to the typed client group (`api.sales.invoiceCreate`).
6. **Tests:** service test (happy path, permission denied, validation, idempotent retry); a contract test that the command exists in both adapters runs in CI.

## Reads
List/search commands are paged (`cursor`, `limit`) and filter server-side. Read-only commands use the read connection pool, never the writer.
