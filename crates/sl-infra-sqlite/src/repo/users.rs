//! `users`, `user_roles`, `roles`, `role_permissions` (F01 §6).

use super::{SqlResultExt, SqlTx, one_row, opt};
use rusqlite::{Row, params};
use sl_app::error::AppResult;
use sl_app::ports::{NewUser, RoleFields, RoleRepo, RoleRow, UserRepo, UserRow};

const USER_COLS: &str = "id, code, full_name, password_hash, pin_hash, is_system, failed_attempts,
     locked_until, default_printer_profile_id, last_login_at, is_active, row_version";

fn user_row(r: &Row<'_>) -> rusqlite::Result<UserRow> {
    Ok(UserRow {
        id: r.get(0)?,
        code: r.get(1)?,
        full_name: r.get(2)?,
        password_hash: r.get(3)?,
        pin_hash: r.get(4)?,
        is_system: r.get(5)?,
        failed_attempts: r.get(6)?,
        locked_until: r.get(7)?,
        default_printer_profile_id: r.get(8)?,
        last_login_at: r.get(9)?,
        is_active: r.get(10)?,
        row_version: r.get(11)?,
    })
}

impl UserRepo for SqlTx<'_> {
    fn get(&self, id: i64) -> AppResult<Option<UserRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {USER_COLS} FROM users WHERE id = ?1"),
            [id],
            user_row,
        ))
    }

    fn find_by_code(&self, code: &str) -> AppResult<Option<UserRow>> {
        opt(self.conn.query_row(
            &format!("SELECT {USER_COLS} FROM users WHERE code = ?1"),
            [code],
            user_row,
        ))
    }

    fn list(&self, include_inactive: bool) -> AppResult<Vec<UserRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {USER_COLS} FROM users
                 WHERE is_system = 0 AND (?1 OR is_active = 1) ORDER BY code"
            ))
            .app()?;
        stmt.query_map([include_inactive], user_row)
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn active_owner_ids(&self) -> AppResult<Vec<i64>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT u.id FROM users u
                 JOIN user_roles ur ON ur.user_id = u.id
                 JOIN roles r ON r.id = ur.role_id
                 WHERE r.code = 'OWNER' AND u.is_active = 1 AND u.is_system = 0
                 ORDER BY u.id",
            )
            .app()?;
        stmt.query_map([], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn insert(&self, u: &NewUser<'_>) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO users (code, full_name, password_hash, pin_hash,
                                    default_printer_profile_id, created_at, created_by)
                 VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)",
                params![
                    u.code,
                    u.full_name,
                    u.password_hash,
                    u.pin_hash,
                    u.default_printer_profile_id,
                    u.at,
                    u.by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update_profile(
        &self,
        id: i64,
        full_name: &str,
        is_active: bool,
        default_printer_profile_id: Option<i64>,
        at: &str,
        by: i64,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE users SET full_name = ?2, is_active = ?3, default_printer_profile_id = ?4,
                        updated_at = ?5, updated_by = ?6, row_version = row_version + 1
                 WHERE id = ?1 AND is_system = 0",
                params![id, full_name, is_active, default_printer_profile_id, at, by],
            )
            .app()?;
        one_row(n, "User")
    }

    fn set_password_hash(&self, id: i64, hash: &str, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE users SET password_hash = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1
                 WHERE id = ?1 AND is_system = 0",
                params![id, hash, at, by],
            )
            .app()?;
        one_row(n, "User")
    }

    fn set_pin_hash(&self, id: i64, hash: Option<&str>, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE users SET pin_hash = ?2, updated_at = ?3, updated_by = ?4,
                        row_version = row_version + 1
                 WHERE id = ?1 AND is_system = 0",
                params![id, hash, at, by],
            )
            .app()?;
        one_row(n, "User")
    }

    fn set_lock_state(
        &self,
        id: i64,
        failed_attempts: i64,
        locked_until: Option<&str>,
    ) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE users SET failed_attempts = ?2, locked_until = ?3 WHERE id = ?1",
                params![id, failed_attempts, locked_until],
            )
            .app()?;
        one_row(n, "User")
    }

    fn record_login(&self, id: i64, at: &str) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE users SET failed_attempts = 0, locked_until = NULL, last_login_at = ?2
                 WHERE id = ?1",
                params![id, at],
            )
            .app()?;
        one_row(n, "User")
    }

    fn role_codes(&self, id: i64) -> AppResult<Vec<String>> {
        let mut stmt = self
            .conn
            .prepare(
                "SELECT r.code FROM user_roles ur JOIN roles r ON r.id = ur.role_id
                 WHERE ur.user_id = ?1 ORDER BY r.id",
            )
            .app()?;
        stmt.query_map([id], |r| r.get(0))
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()
    }

    fn set_roles(&self, id: i64, role_ids: &[i64]) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM user_roles WHERE user_id = ?1", [id])
            .app()?;
        for role_id in role_ids {
            self.conn
                .execute(
                    "INSERT INTO user_roles (user_id, role_id) VALUES (?1, ?2)",
                    params![id, role_id],
                )
                .app()?;
        }
        Ok(())
    }
}

const ROLE_COLS: &str = "r.id, r.code, r.name, r.is_system, r.allow_pin_login, r.idle_minutes,
     r.backdate_days, r.is_active, r.row_version";

impl SqlTx<'_> {
    fn roles_where(&self, clause: &str, param: rusqlite::types::Value) -> AppResult<Vec<RoleRow>> {
        let mut stmt = self
            .conn
            .prepare(&format!(
                "SELECT {ROLE_COLS} FROM roles r {clause} ORDER BY r.id"
            ))
            .app()?;
        let mut roles = stmt
            .query_map([param], |r| {
                Ok(RoleRow {
                    id: r.get(0)?,
                    code: r.get(1)?,
                    name: r.get(2)?,
                    is_system: r.get(3)?,
                    allow_pin_login: r.get(4)?,
                    idle_minutes: r.get(5)?,
                    backdate_days: r.get(6)?,
                    is_active: r.get(7)?,
                    row_version: r.get(8)?,
                    permissions: Vec::new(),
                })
            })
            .app()?
            .collect::<rusqlite::Result<Vec<_>>>()
            .app()?;
        let mut perms = self
            .conn
            .prepare(
                "SELECT permission FROM role_permissions WHERE role_id = ?1 ORDER BY permission",
            )
            .app()?;
        for role in &mut roles {
            role.permissions = perms
                .query_map([role.id], |r| r.get(0))
                .app()?
                .collect::<rusqlite::Result<Vec<_>>>()
                .app()?;
        }
        Ok(roles)
    }
}

impl RoleRepo for SqlTx<'_> {
    fn list(&self) -> AppResult<Vec<RoleRow>> {
        self.roles_where("WHERE ?1 IS NULL", rusqlite::types::Value::Null)
    }

    fn by_code(&self, code: &str) -> AppResult<Option<RoleRow>> {
        Ok(self
            .roles_where("WHERE r.code = ?1", code.to_string().into())?
            .into_iter()
            .next())
    }

    fn for_user(&self, user_id: i64) -> AppResult<Vec<RoleRow>> {
        self.roles_where(
            "JOIN user_roles ur ON ur.role_id = r.id WHERE ur.user_id = ?1 AND r.is_active = 1",
            user_id.into(),
        )
    }

    fn insert(&self, code: &str, f: &RoleFields<'_>, at: &str, by: i64) -> AppResult<i64> {
        self.conn
            .execute(
                "INSERT INTO roles (code, name, is_system, allow_pin_login, idle_minutes,
                                    backdate_days, created_at, created_by)
                 VALUES (?1, ?2, 0, ?3, ?4, ?5, ?6, ?7)",
                params![
                    code,
                    f.name,
                    f.allow_pin_login,
                    f.idle_minutes,
                    f.backdate_days,
                    at,
                    by
                ],
            )
            .app()?;
        Ok(self.conn.last_insert_rowid())
    }

    fn update(&self, id: i64, f: &RoleFields<'_>, at: &str, by: i64) -> AppResult<()> {
        let n = self
            .conn
            .execute(
                "UPDATE roles SET name = ?2, allow_pin_login = ?3, idle_minutes = ?4,
                        backdate_days = ?5, updated_at = ?6, updated_by = ?7,
                        row_version = row_version + 1
                 WHERE id = ?1",
                params![
                    id,
                    f.name,
                    f.allow_pin_login,
                    f.idle_minutes,
                    f.backdate_days,
                    at,
                    by
                ],
            )
            .app()?;
        one_row(n, "Role")
    }

    fn set_permissions(&self, id: i64, permissions: &[String]) -> AppResult<()> {
        self.conn
            .execute("DELETE FROM role_permissions WHERE role_id = ?1", [id])
            .app()?;
        for p in permissions {
            self.conn
                .execute(
                    "INSERT INTO role_permissions (role_id, permission) VALUES (?1, ?2)",
                    params![id, p],
                )
                .app()?;
        }
        Ok(())
    }
}
