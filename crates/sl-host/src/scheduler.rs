//! Runs the scheduled backups (F20-FR-001) for the desktop and server hosts.
//!
//! [`spawn`] starts one thread that checks the schedule once a minute, starting at start-up
//! (so a backup missed while the shop was closed is taken when it opens). The check is
//! [`sl_app::backups::BackupTrigger::Due`]: the daily backup once its time has passed.
//! [`backup_on_close`] is the close check; the desktop shell calls it when the app exits.
//! Nothing runs while a restore waits (the app refuses writes then).

use sl_app::App;
use sl_app::backups::BackupTrigger;
use std::sync::Arc;
use std::time::Duration;

/// How often the schedule is checked.
const TICK: Duration = Duration::from_secs(60);

/// Start the schedule thread. The thread ends with the process.
pub fn spawn(app: Arc<App>) -> std::io::Result<std::thread::JoinHandle<()>> {
    std::thread::Builder::new()
        .name("storeline-backup-schedule".to_string())
        .spawn(move || {
            loop {
                run_check(&app, BackupTrigger::Due);
                std::thread::sleep(TICK);
            }
        })
}

/// The close check: a backup when data changed since the last good backup. Errors are
/// logged, never raised, so a failed backup does not stop the app from closing.
pub fn backup_on_close(app: &App) {
    run_check(app, BackupTrigger::Close);
}

fn run_check(app: &App, trigger: BackupTrigger) {
    match app.backup_scheduled(trigger) {
        Ok(Some(info)) => tracing::info!(
            file = ?info.file_name,
            verified = info.verified,
            ?trigger,
            "scheduled backup taken"
        ),
        Ok(None) => {}
        Err(e) => tracing::warn!(error = %e.message, ?trigger, "scheduled backup failed"),
    }
}
