# F01 — Users, Login, Roles & Permissions

## 1. Purpose
Identify every user, control what each one can do, and stamp every record with who did it.

## 2. Actors
Owner (manages users and roles); all staff (log in).

## 3. Functional requirements

| ID | Requirement | Pri |
|---|---|---|
| F01-FR-001 | On first run with an empty database, the only screen is "Create Owner account" (code, name, password, PIN). It shows a one-time recovery code. | M |
| F01-FR-002 | Log in with user code + password, or user code + PIN when the role allows it. | M |
| F01-FR-003 | Owner can create, edit and deactivate users, assign roles, reset passwords/PINs and unlock accounts. A user who has posted documents cannot be deleted, only deactivated. | M |
| F01-FR-004 | Owner can create and edit roles by ticking permissions from the permission catalogue. Seeded roles: Owner, Manager, Cashier, Storekeeper, Accountant. | M |
| F01-FR-005 | Users can change their own password and PIN. | M |
| F01-FR-006 | Quick switch (`Ctrl+L`): the screen locks and another user logs in with a PIN. The previous user's drafts are parked and hidden from the new user. | S |
| F01-FR-007 | Supervisor approval dialog for restricted actions: approver code + PIN + reason → single-use approval token (valid 2 min). The approver is recorded on the document and in the audit trail. The token is bound to the requesting user, cannot be approved by that same user, and, where the action targets an existing record (a last-cost change), to that record. | M |
| F01-FR-008 | The logged-in user is recorded as creator of every document. No re-typing of user codes on documents. | M |
| F01-FR-009 | Idle timeout per role (SEC-005); lockout after failed attempts (SEC-003). | M |
| F01-FR-010 | Owner password recovery with the recovery code; a new recovery code is issued afterwards. | M |
| F01-FR-011 | Optional default printer profile per user. | C |
| F01-FR-012 | First run also asks for the business type: vehicle parts shop or general retail. The answer sets the module switches (F02-FR-009). It can be changed later in Settings. If the switches cannot be saved, the Owner account is still created and a message says where to change them. | S |

## 4. Business rules
- F01-BR-001 User code: 2–20 characters (A–Z, 0–9, `-`), unique.
- F01-BR-002 Password at least 6 characters; PIN 4–6 digits and not equal to the user code.
- F01-BR-003 At least one active user must always hold the Owner role.
- F01-BR-004 Permissions from all of a user's roles add together.
- F01-BR-005 Owner-only rights are held by the Owner role alone: `items.last_cost.approve`, `stock.opening.approve`, `gl.year.close`, `backup.restore`, `audit.view`, and the wildcards `settings.*`, `users.*` and `roles.*`. A custom role cannot be given them by name or through a wildcard; the server refuses the change (`OWNER_ONLY`).

## 5. Screens
Login (while no Owner exists, the same screen shows the first-run set-up: user code, name, password and PIN with confirmation, and business type, then the one-time recovery code and a Continue action before the dashboard opens) · Users list / User edit · Roles list / Role edit (permission tree) · Change my password · Approval dialog.

- **Owner recovery:** the login screen has a "forgot" button. It asks for the user code, the recovery code and a new password, then shows a new one-time recovery code.
- **Users:** `Ins` new user, `Enter` edit, `F5` refresh. In the edit dialog `F5` saves. A locked user has a "Locked" tag in the list and an Unlock button in the edit dialog.
- **Roles:** arrow keys move, `Space` or `Enter` ticks a permission, `F5` saves, `Ins` creates a role, `Alt+R` refreshes. A new role has a code and a name and can start with the permissions of an existing role other than Owner.
- **Change my password or PIN:** an action in the command palette (`Ctrl+K`). It asks for the current password and for the new value twice.

## 6. Data
`users` (id, code UNIQUE, full_name, password_hash, pin_hash NULL, is_active, failed_attempts, locked_until NULL, default_printer_profile_id NULL, last_login_at)
`roles` (id, code UNIQUE, name, is_system) · `role_permissions` (role_id, permission) · `user_roles` (user_id, role_id)
`sessions` (id, token_hash, user_id, started_at, last_seen_at, ended_at, client) · `owner_recovery` (code_hash, created_at)

## 7. Backend commands
`auth_setup_owner`, `auth_login`, `auth_logout`, `auth_approve(action, approver_code, secret, reason)`, `auth_change_secret`, `auth_recover_owner`, `users_list/get/create/update/deactivate/unlock/reset_secret`, `roles_list/get/create/update`, `permissions_catalogue`.
Errors: `AUTH_INVALID`, `AUTH_LOCKED`, `FORBIDDEN`, `LAST_OWNER`.

## 8. Acceptance criteria
- F01-AC-001 Empty database → only the owner set-up screen is reachable.
- F01-AC-002 Cashier cannot see Settings, and the settings commands return `FORBIDDEN`.
- F01-AC-003 After 5 wrong passwords, the correct password is refused for 5 minutes.
- F01-AC-004 A price below cost is approved by a manager → invoice posts with `approved_by` and an audit row.
- F01-AC-005 No password or PIN is stored in readable form.
- F01-AC-006 A Manager cannot approve their own last-cost change, and an approval issued for one item is refused for another item or another user.
- F01-AC-007 Many wrong attempts sent at the same moment count as 5 at most; the account is locked and a correct secret is refused until the lock ends.
- F01-AC-008 First run with "general retail" chosen → after login the vehicle, mechanic and insurance menus are not shown.
