# Storeline UI (UI-first prototype)

Svelte 5 (runes) + Vite + TypeScript strict. This is **slice 1 "Shell & platform"** of the
[UI-first prototype plan](../docs/04-plan/ui-prototype.md). It runs in a browser on a `MockTransport`
with seeded demo data; there is no Rust backend yet. The shell, components, keyboard manager and theme
carry over to M0–M6; the mock backend is replaced.

## Commands

```sh
pnpm install          # once
pnpm dev              # http://localhost:5173
pnpm check            # svelte-check, TypeScript strict
pnpm lint             # ESLint + Prettier --check   (pnpm format fixes formatting)
pnpm test             # Vitest + Testing Library
pnpm build            # production build + bundle budget (< 500 KB gzip, fonts excluded)
pnpm e2e              # Playwright keyboard flows (first: pnpm exec playwright install chromium)
```

URL switches: `?reset=1` restores the seed, `?probe=1` opens the key-probe page.

## Demo users (shown on the login screen)

| Code    | Name                  | Role        | PIN    |
| ------- | --------------------- | ----------- | ------ |
| `OWNER` | Sumudu Perera         | Owner       | `1111` |
| `MGR`   | Nimali Fernando       | Manager     | `2222` |
| `CASH`  | Kasun Jayasinghe      | Cashier     | `3333` |
| `STORE` | Ranjith Bandara       | Storekeeper | `4444` |
| `ACC`   | Dilani Wickramasinghe | Accountant  | `5555` |

On the login and lock screens `Alt+1…5` picks a user. Five wrong PINs lock that user for 5 minutes.

## Keys in this slice

`Ctrl+K` palette · `F1` help · `F9` calculator (`Ctrl+Enter` pastes into the field) · `Ctrl+L` lock / quick switch ·
`Alt+S K P C U M A R T` modules · `Alt+1…9` tab n · `Ctrl+Tab` / `Alt+.` next tab · `Ctrl+B` menu rail ·
`Esc` closes a tab · `Ctrl+Shift+D` demo panel · `Ctrl+Shift+F` feedback note. `?probe=1` tells you which of
these your browser lets the page see. Run the demo in an app window (`msedge --app=http://localhost:5173 --start-fullscreen`).

## What is mocked

Everything behind `lib/api/mock/`: authentication (plain-text PINs, no idle timeout), persistence (one
`localStorage` snapshot, key `storeline-proto:v<seed>`), latency (demo panel: instant / normal / 1.5 s), printer
status, the 120 items, 25 customers, 15 suppliers, company profile, settings, number series, backups, and the
dashboard figures (sales, receipts and drafts are static; stock, receivables and payables derive from the seed).
Screens other than Login and Dashboard are **"coming in a later prototype slice"** panels; the menu, permissions
and `Ctrl+K` entries are final.

## Layout

```
src/lib/api/        Transport, typed client, contract DTOs, mock/ (only runtime.ts and tests import it)
src/lib/keyboard/   shortcut manager (global < screen < grid < dialog), key helpers, probe page
src/lib/shell/      Shell, menu, tabs, status bar, palette, help, calculator, lock, demo panel, screen registry
src/lib/session/    session + permission store
src/lib/format/     money, qty, pct, date (integer cents / thousandths / basis points)
src/lib/i18n/       en.json and t()
src/screens/        screens; add new ones in screens/index.ts (registerScreens)
```

Rules enforced by lint: screens and the shell never import from `lib/api/mock` or `@tauri-apps/*`; all visible
text goes through `t()` (a test checks every key exists).
