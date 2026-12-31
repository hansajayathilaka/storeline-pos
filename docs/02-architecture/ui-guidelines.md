# UI Guidelines (keyboard-first)

## 1. Layout

- Left: collapsible module menu (Sales, Stock, Purchasing, Master data, Accounts, Reports, Settings). `Alt+<letter>` opens a module, unless the open screen uses the same key: the screen wins, and `Ctrl+K` still opens any screen.
- Master data holds the records other screens pick from: items, categories, makes, vehicle models, countries/units/banks, customers, suppliers and mechanics. Cheques and the chart of accounts are under Accounts.
- Menus, fields, filters, reports and shortcuts of a module that is switched off are not shown (F02 §4.1).
- Command palette (`Ctrl+K`): type the name of any screen or action. Changing your own password or PIN is an action here.
- Bottom status bar: user, role, business date, printer status, backup status, and the key legend for the current screen.
- Screens open as tabs (`Ctrl+Tab` to switch). Draft documents survive tab switching.

## 2. Global shortcuts

| Key | Action |
|---|---|
| `F1` | Help for current screen |
| `F2` | New invoice |
| `F3` | Item search |
| `F4` | Customer search |
| `F5` | Save / post / finish |
| `F6` | Park draft |
| `F8` | Print / reprint |
| `F9` | Calculator |
| `F10` | Search list for current field |
| `Esc` | Cancel / close / back |
| `Enter` | Accept field, move to next |
| `↑ ↓` | Move between rows / fields |
| `Ctrl+L` | Lock screen (quick PIN switch) |

Common keys on list and card screens: `Ins` new, `Enter` open, `F5` refresh, `Alt+E` edit the open customer, supplier or mechanic. Other `Alt` keys belong to one screen and are listed in its feature spec.

## 3. Components

| Component | Behaviour |
|---|---|
| Lookup field | Exact code or barcode fills directly; partial text opens a live-filtered list (FTS) showing code, description, make, vehicle, bin, on-hand, price. `Enter` picks. |
| Multi-select | Chosen values show as chips in the field. Typing filters the list; `↑↓` move; `Enter` adds or removes the highlighted value and keeps the list open; `Backspace` in the empty field removes the last chip; `Esc` closes the list. |
| Line grid | Spreadsheet-like: `Enter` moves right then down; `Ins` adds a row; `Ctrl+Del` deletes a row; totals update live. |
| Money input | Right-aligned; accepts `1250` or `1,250.50`. |
| Date input | Shortcuts per NFR-LOC-002. |
| Confirm | Single-key `Y`/`N` with the safe default highlighted. |
| Warning banner | Lists non-blocking warnings (negative stock, credit limit); `Ctrl+Enter` acknowledges and continues. When a post is refused for warnings, the screen says that the document is not saved and moves the focus to the button that accepts them. |
| Approval dialog | Approver code + PIN + reason. |
| Form dialog | `Enter` moves to the next field, `F5` saves, `Esc` cancels. When the save is refused for warnings, `Ctrl+Enter` accepts them and sends the form again. |

## 4. Visual

- High contrast; base font 15 px (counter screen 17 px); light and dark themes.
- Text size (Settings, General tab): normal, large or extra large. Kept per device, not a shop setting.
- Feedback comments (Settings, General tab): on or off, kept per device (F02-FR-010).
- Numbers in tabular figures, right-aligned; negative amounts in red.
- Cost and profit hidden without permission.

## 5. Accessibility

Visible focus, logical tab order, text labels on all icons, minimum target size 32 px.
