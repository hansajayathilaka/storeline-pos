---
name: ui-screen
description: Build a keyboard-first Storeline screen in Svelte 5 - folder layout, shared components, shortcut registration, warnings and approvals flow, i18n, permissions and tests. Use when creating or reworking any screen in ui/src/screens.
---

# Build a screen

## Files
```
ui/src/screens/<feature>/
├─ <Name>Screen.svelte      layout + wiring
├─ <name>.state.svelte.ts   screen state with runes (draft, selection, loading, errors)
├─ <name>.keys.ts           shortcut registrations for this screen
└─ <Name>Screen.test.ts     component tests with MockTransport
```
Register the screen in the module menu and the command palette (`Ctrl+K`).

## Build with the shared components
LookupField (items/customers/suppliers: exact code or barcode fills directly, partial text opens the live list), LineGrid (`Enter` right then down, `Ins` add, `Ctrl+Del` delete), MoneyInput, QtyInput, DateInput (`t`, `+n`, `-n`, `ddmmyy`), Confirm (`Y`/`N`, safe default), WarningBanner, ApprovalDialog. If a component is missing, add it to `ui/src/lib/components/` rather than building a one-off.

## Keys
Global keys from `docs/02-architecture/ui-guidelines.md` §2 must keep their meaning on every screen (`F5` save/post, `Esc` back, `F3` item search, `F4` customer search, `F6` park, `F8` print, `F10` field list). Screen-specific keys go in `<name>.keys.ts` and appear in the status-bar legend. Test that the whole flow works without a mouse.

## Data flow
1. Load via the typed client (`api.<area>.<method>`), never `invoke`.
2. Before posting a document, call `*_validate`; show `warnings[]` in the WarningBanner; `Ctrl+Enter` re-submits with `acknowledged_warnings`.
3. Generate `client_request_id` once per draft (UUID v7) and reuse it on retry.
4. Show backend `ApiError.message` in plain words with how to fix it; focus the field named in `details`.
5. After posting, display the totals and number the backend returns, then offer print (`F8`).

## Rules
- Money/qty are integers; format only for display. No business rules in the screen.
- Cost/profit only with `items.view_cost`.
- Every visible string via `t()`.
- Fits 1366×768; counter screen at 17 px base font; tabular figures; negatives in red.
- Drafts survive tab switches (keep state in the tab store).
