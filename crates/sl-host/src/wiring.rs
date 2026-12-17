//! Builds the application from the real infrastructure (backend plan §4.6):
//! SQLite store + bootstrap, Argon2 hasher, the real clock and the print
//! renderer. Host crates are composition roots, so they may touch every infra crate.

use sl_app::ports::SystemClock;
use sl_app::{App, AppDeps};
use sl_infra_print::{OutputSink, PrintRenderer};
use sl_infra_sqlite::{
    Argon2Hasher, Db, OpenMode, OsRandom, SqliteStore, bootstrap, schema_version,
};
use std::error::Error;
use std::path::Path;
use std::sync::Arc;

/// The built application plus the schema version for `GET /api/version`.
pub struct Wiring {
    pub app: Arc<App>,
    pub schema_version: i64,
}

/// Open (creating/upgrading if needed) the shop database and build [`App`].
/// Print jobs go to the printer profile's Windows queue (RAW) on Windows, and are
/// written as `.prn` / `.svg` / `.pdf` files into `print_out_dir` otherwise.
///
/// # Errors
/// When the folders cannot be created, the database cannot be opened or
/// migrated, or the application cannot be assembled.
pub fn build(
    data_dir: &Path,
    print_out_dir: &Path,
    app_version: &str,
) -> Result<Wiring, Box<dyn Error>> {
    let db_path = data_dir.join("shop.db");
    if let Some(parent) = db_path.parent() {
        std::fs::create_dir_all(parent)?;
    }

    // A restore requested in the last session is applied here, before the database is
    // opened or migrated (F20-FR-006). The restored file is then checked by bootstrap.
    let applied = crate::restore::apply_pending_restore(data_dir, &db_path);

    let report = bootstrap(&db_path, &data_dir.join("backups"), app_version)?;
    tracing::info!(
        from_version = report.from_version,
        to_version = report.to_version,
        backed_up = report.backed_up,
        "database ready"
    );

    let db = Db::open(&db_path, OpenMode::ReadWrite)?;
    if let Some(marker) = &applied {
        let restored_at = sl_infra_backup::now_utc_iso();
        sl_infra_sqlite::maintenance::record_restore(&db, marker, &restored_at, app_version)?;
        tracing::warn!(
            backup = %marker.backup_file,
            safety = %marker.safety_file,
            "a backup was restored at start-up"
        );
    }
    let store = Arc::new(SqliteStore::new(db));
    let app = App::new(AppDeps {
        store: store.clone(),
        clock: Arc::new(SystemClock),
        ids: Arc::new(OsRandom),
        hasher: Arc::new(Argon2Hasher),
        renderer: Arc::new(PrintRenderer),
        print_sink: Arc::new(OutputSink::at(print_out_dir)),
        backups: store.clone(),
        maintenance: store,
        backups_dir: data_dir.join("backups"),
        logs_dir: Some(data_dir.join("logs")),
        app_version: app_version.to_string(),
    })?;

    Ok(Wiring {
        app: Arc::new(app),
        schema_version: i64::from(schema_version()),
    })
}
