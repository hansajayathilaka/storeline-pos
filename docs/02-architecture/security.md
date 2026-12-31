# Security

| ID | Requirement | Pri |
|---|---|---|
| SEC-001 | Each user logs in with user code + password (≥ 6 characters) or a PIN (4–6 digits) if their role allows PIN login. | M |
| SEC-002 | Passwords and PINs are stored only as Argon2id hashes. No master codes or bypass codes exist. | M |
| SEC-003 | After 5 failed attempts the account locks for 5 minutes; the owner can unlock it. | M |
| SEC-004 | First run forces creation of the Owner account and shows a one-time recovery code for owner password reset. | M |
| SEC-005 | A session ends on logout, app close or idle timeout (cashier 15 min, others 60 min, configurable). Re-login with PIN. | M |
| SEC-006 | Permissions are checked in the backend services; the UI only hides what the user cannot do. | M |
| SEC-007 | Restricted actions use supervisor approval with a reason; recorded in the audit trail. | M |
| SEC-008 | Audit trail (F21) records logins, master changes, document actions, overrides, settings changes, backups and restores. Append-only. | M |
| SEC-009 | Cost, profit and the price-code key are hidden from users without `items.view_cost`. | M |
| SEC-010 | The data and backup folders are restricted to the app's Windows user group. | S |
| SEC-011 | Optional encryption of the database and backups at rest. | C |
| SEC-012 | LAN mode: binds to the local network only, TLS with a pinned certificate, per-session token. Until LAN mode exists the server binds to loopback only; a LAN bind needs an explicit opt-in (`--allow-lan`) and logs a warning. | S (LAN) |
| SEC-013 | No operating-system shell or command execution from the UI. | M |
| SEC-014 | Customer personal data is excluded from logs; exports need `reports.export`. | M |
| SEC-015 | The local HTTP API answers only requests that cannot come from another web site: `Host` must be a local or configured name (DNS-rebinding defence), `Origin` the server's own (or the dev server's in `--dev`), and POST bodies `application/json`. | M |
| SEC-016 | Unexpected failures show a generic message and an `error_id`; database and system detail goes to the log only. | M |
| SEC-017 | Feedback comments (F02-FR-010) are the only data the app sends out of the shop by itself, and only after they are switched on. The text on the screen, the tab title and the page address are never sent. The receiving store accepts new comments only: nobody can read, change or delete them through its public API. | M |
