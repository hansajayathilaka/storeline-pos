# F21 — Audit Trail

## 1. Purpose
Answer "who did what, when, and what changed" for every master record, document, setting, login and override.

## 2. Actors
Owner (viewer); system (records events).

## 3. Functional requirements
| ID | Requirement | Pri |
|---|---|---|
| F21-FR-001 | Record an audit event for: login, logout, failed login, lockout; create/update/deactivate of any master record (with field-level old → new values); post, void, reverse, print and reprint of any document; overrides (approver, reason); changes to settings, number series, posting map, roles and permissions; period open/close; backup/restore; data import runs; exports. | M |
| F21-FR-002 | Event fields: timestamp, user, approver (for overrides), action, entity type, entity id/code, summary, change details (JSON), PC name / client, app version. | M |
| F21-FR-003 | The audit log is **append-only**: no update or delete command; a database trigger blocks UPDATE and DELETE; each row stores the hash of the previous row (hash chain) so tampering can be detected. | M |
| F21-FR-004 | Viewer (Owner): filter by date, user, entity, action; open the entity; export. | M |
| F21-FR-005 | Item price history and customer credit-limit changes shown on the item and customer cards. | S |
| F21-FR-006 | Retention: kept indefinitely; entries older than 5 years can be archived to a separate file. | C |

## 4. Screens
Audit log viewer · History tab on item, customer and supplier cards.

## 5. Data
`audit_log` (id, at, user_id, approver_id, action, entity_type, entity_id, entity_code, summary, diff_json, client, app_version, prev_hash, hash).

## 6. Backend commands
`audit_search(filters, cursor)`, `audit_verify_chain()`.

## 7. Acceptance criteria
- F21-AC-001 Changing an item's selling price from 445 to 460 creates one audit row with diff `{selling_price: [44500, 46000]}`.
- F21-AC-002 A direct `UPDATE audit_log` fails; a row altered with an external tool is detected by `audit_verify_chain`.
