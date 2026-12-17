//! A test [`App`] on an in-memory database with a fixed clock (backend plan
//! §10): real migrations, real repositories and real Argon2id hashing.

use parking_lot::Mutex;
use sl_app::error::{AppError, AppResult};
use sl_app::ports::{Clock, IdGen};
use sl_app::render::{PrintSink, RenderFormat, SinkJob};
use sl_app::{App, AppDeps, Ctx};
use sl_contract::dto::{LoginRequest, SetupOwnerRequest, SetupOwnerResponse, UsersCreateRequest};
use sl_domain::date::Timestamp;
use sl_infra_sqlite::seed::{self, SeedOptions};
use sl_infra_sqlite::{Argon2Hasher, Db, OpenMode, SqliteStore};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// 10:00 in Colombo on 15 December 2026.
pub const START: &str = "2026-12-15T04:30:00Z";

/// The committed master-data fixture (backend plan §5).
pub const SEED_FIXTURE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../fixtures/seed/storeline-seed.v1.json"
);

/// Owner created by [`TestApp::with_owner`].
pub const OWNER_CODE: &str = "OWNER1";
pub const OWNER_PASSWORD: &str = "owner-pass";
pub const OWNER_PIN: &str = "9876";

/// A clock that only moves when a test moves it.
#[derive(Debug)]
pub struct FixedClock(Mutex<Timestamp>);

impl FixedClock {
    /// # Panics
    /// On an invalid ISO-8601 timestamp (test set-up only).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn at(iso: &str) -> Self {
        Self(Mutex::new(
            Timestamp::from_iso8601(iso).expect("valid test timestamp"),
        ))
    }

    pub fn advance_minutes(&self, minutes: i64) {
        let mut t = self.0.lock();
        *t = t.plus_minutes(minutes);
    }

    /// Moves the clock to `iso`, forwards or backwards (month-end tests need both).
    /// # Panics
    /// On an invalid ISO-8601 timestamp (test set-up only).
    #[allow(clippy::expect_used)]
    pub fn set(&self, iso: &str) {
        *self.0.lock() = Timestamp::from_iso8601(iso).expect("valid test timestamp");
    }
}

impl Clock for FixedClock {
    fn now(&self) -> Timestamp {
        *self.0.lock()
    }
}

/// Deterministic "random" bytes (splitmix64), unique per call.
#[derive(Debug, Default)]
pub struct SeqIds(AtomicU64);

impl IdGen for SeqIds {
    fn random_bytes(&self, n: usize) -> AppResult<Vec<u8>> {
        let mut state = self
            .0
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(0x9E37_79B9);
        let mut out = Vec::with_capacity(n);
        while out.len() < n {
            state = state.wrapping_add(0x9E37_79B9_7F4A_7C15);
            let mut z = state;
            z = (z ^ (z >> 30)).wrapping_mul(0xBF58_476D_1CE4_E5B9);
            z = (z ^ (z >> 27)).wrapping_mul(0x94D0_49BB_1331_11EB);
            z ^= z >> 31;
            out.extend_from_slice(&z.to_le_bytes());
        }
        out.truncate(n);
        Ok(out)
    }
}

/// One job a [`MemorySink`] received.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Delivered {
    pub name: String,
    pub format: RenderFormat,
    /// One entry per output unit, in print order.
    pub pages: Vec<Vec<u8>>,
    /// The printer profile the job was sent to, when one was chosen.
    pub printer_profile_id: Option<i64>,
}

/// A print sink that keeps what it is given; [`MemorySink::fail_next`] makes
/// the following deliveries fail (a printer that is off).
#[derive(Debug, Default)]
pub struct MemorySink {
    jobs: Mutex<Vec<Delivered>>,
    failing: AtomicBool,
}

impl MemorySink {
    /// Make every delivery fail (`true`) or work again (`false`).
    pub fn set_failing(&self, failing: bool) {
        self.failing.store(failing, Ordering::Relaxed);
    }

    /// Everything delivered so far.
    #[must_use]
    pub fn delivered(&self) -> Vec<Delivered> {
        self.jobs.lock().clone()
    }
}

impl PrintSink for MemorySink {
    fn deliver(&self, job: &SinkJob<'_>) -> AppResult<String> {
        if self.failing.load(Ordering::Relaxed) {
            return Err(AppError::new(
                sl_contract::ErrorCode::PrintFailed,
                "The print job could not be sent. Check the printer and try again.",
            ));
        }
        self.jobs.lock().push(Delivered {
            name: job.name.to_string(),
            format: job.format,
            pages: job.payloads.to_vec(),
            printer_profile_id: job.device.map(|d| d.printer_profile_id),
        });
        Ok(job.name.to_string())
    }
}

pub struct TestApp {
    pub app: App,
    pub db: Arc<Db>,
    pub clock: Arc<FixedClock>,
    pub sink: Arc<MemorySink>,
    /// Keeps a file database's folder alive (see [`TestApp::on_disk`]).
    dir: Option<tempfile::TempDir>,
    /// The backups folder of this app (kept alive for the test).
    backups: tempfile::TempDir,
}

impl TestApp {
    /// Empty, migrated database (no Owner yet).
    ///
    /// # Panics
    /// When the database or app cannot be built (test set-up only).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn new() -> Self {
        let db = Arc::new(Db::open_in_memory().expect("in-memory db"));
        Self::on(db)
    }

    /// With the master-data fixture loaded (refdata, items, parties).
    ///
    /// # Panics
    /// When the fixture cannot be read or imported.
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn seeded() -> Self {
        let db = Db::open_in_memory().expect("in-memory db");
        let bytes = std::fs::read(SEED_FIXTURE).expect("seed fixture");
        seed::apply(
            &db,
            &bytes,
            SeedOptions {
                profile: sl_app::seed::SeedProfile::Base,
                allow_demo_users: false,
                dry_run: false,
                source_name: "storeline-seed.v1.json",
                app_version: "test",
                actor_user_id: 1,
                audit_action: "seed.applied",
                client: Some("sl-cli"),
                keep_company_details: false,
            },
        )
        .expect("seed import");
        Self::on(Arc::new(db))
    }

    #[allow(clippy::expect_used)]
    fn on(db: Arc<Db>) -> Self {
        let clock = Arc::new(FixedClock::at(START));
        let sink = Arc::new(MemorySink::default());
        let backups = tempfile::tempdir().expect("temporary backups folder");
        let store = Arc::new(SqliteStore::from_shared(Arc::clone(&db)));
        let app = App::new(AppDeps {
            store: store.clone(),
            clock: clock.clone(),
            ids: Arc::new(SeqIds::default()),
            hasher: Arc::new(Argon2Hasher),
            renderer: Arc::new(sl_infra_print::PrintRenderer),
            print_sink: sink.clone(),
            backups: store.clone(),
            maintenance: store,
            backups_dir: backups.path().to_path_buf(),
            logs_dir: None,
            app_version: "test".to_string(),
        })
        .expect("app");
        Self {
            app,
            db,
            clock,
            sink,
            dir: None,
            backups,
        }
    }

    /// Empty, migrated database in a temporary file, as the shop runs it (WAL with a
    /// busy timeout). Tests that log in from several threads need it: an in-memory
    /// database is shared-cache, where a reader that meets the writer gets
    /// `SQLITE_LOCKED`, which the busy timeout does not retry.
    ///
    /// # Panics
    /// When the temporary database cannot be created (test set-up only).
    #[must_use]
    #[allow(clippy::expect_used)]
    pub fn on_disk() -> Self {
        let dir = tempfile::tempdir().expect("temporary folder");
        let db = Db::open(&dir.path().join("shop.db"), OpenMode::ReadWrite).expect("file db");
        sl_infra_sqlite::migrate(&db).expect("migrations");
        let mut t = Self::on(Arc::new(db));
        t.dir = Some(dir);
        t
    }

    /// The backups folder of this app (F20).
    #[must_use]
    pub fn backups_dir(&self) -> std::path::PathBuf {
        self.backups.path().to_path_buf()
    }

    /// Run first-run set-up; returns the Owner's context and the response.
    ///
    /// # Panics
    /// When set-up fails.
    #[allow(clippy::expect_used)]
    pub fn setup_owner(&self) -> (Ctx, SetupOwnerResponse) {
        let res = self
            .app
            .auth_setup_owner(
                &Ctx::anonymous(),
                SetupOwnerRequest {
                    code: OWNER_CODE.into(),
                    full_name: "Shop Owner".into(),
                    password: OWNER_PASSWORD.into(),
                    pin: OWNER_PIN.into(),
                },
            )
            .expect("setup owner");
        (Ctx::with_token(res.session.token.clone()), res)
    }

    /// Log in and return a context carrying the session token.
    pub fn login(&self, code: &str, secret: &str) -> AppResult<Ctx> {
        self.app
            .auth_login(
                &Ctx::anonymous(),
                LoginRequest {
                    user_code: code.into(),
                    secret: secret.into(),
                },
            )
            .map(|s| Ctx::with_token(s.token))
    }

    /// Create a user with one role, password `<code lower>-pass` and the PIN.
    ///
    /// # Panics
    /// When the user cannot be created.
    #[allow(clippy::expect_used)]
    pub fn create_user(&self, owner: &Ctx, code: &str, role: &str, pin: &str) -> i64 {
        self.app
            .users_create(
                owner,
                UsersCreateRequest {
                    client_request_id: format!("create-{code}"),
                    code: code.into(),
                    full_name: format!("User {code}"),
                    role_codes: vec![role.into()],
                    password: format!("{}-pass", code.to_lowercase()),
                    pin: Some(pin.into()),
                    default_printer_profile_id: None,
                },
            )
            .expect("create user")
            .id
    }

    /// Run SQL directly on the writer (to inspect or tamper in tests).
    ///
    /// # Panics
    /// On SQL errors.
    #[allow(clippy::expect_used)]
    pub fn sql<T>(&self, f: impl FnOnce(&rusqlite::Connection) -> rusqlite::Result<T>) -> T {
        self.db
            .write(|c| f(c).map_err(sl_infra_sqlite::Error::from))
            .expect("sql")
    }
}

impl Default for TestApp {
    fn default() -> Self {
        Self::new()
    }
}
