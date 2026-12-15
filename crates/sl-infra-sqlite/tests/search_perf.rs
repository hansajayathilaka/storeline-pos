//! Perf gate for FTS5 search over a 20,000-item catalogue (backend plan §8,
//! R-2, F04-AC-001). Generates synthetic items derived from the seed shape and
//! asserts a p95 search latency under the CI threshold.
//!
//! Marked `#[ignore]` so the normal `cargo xtask ci` run stays fast; the `perf`
//! CI job runs it in `--release`:
//! `cargo nextest run -p sl-infra-sqlite --release --run-ignored -E 'test(nfr_per_001)'`.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::ports::{ItemRepo, ItemSearchQuery};
use sl_infra_sqlite::repo::SqlTx;
use sl_infra_sqlite::{Db, fts};
use std::time::{Duration, Instant};

const ITEMS: i64 = 20_000;
const SAMPLES: usize = 40;
/// CI gate (backend plan §8); the 100 ms target is measured on the reference PC.
const P95_THRESHOLD: Duration = Duration::from_millis(250);

#[test]
#[ignore = "perf: run in --release via the perf CI job"]
fn nfr_per_001_search_20k_items_p95() {
    let db = Db::open_in_memory().unwrap();
    db.write(|conn| {
        let tx = conn.transaction().unwrap();
        for n in 0..ITEMS {
            let code = format!("MCLU {:05}", n);
            // ~20 % of the catalogue matches the "clutch" search.
            let description = if n % 5 == 0 {
                format!("Clutch plate set - synthetic {n:05}")
            } else {
                format!("Brake shoe set - synthetic {n:05}")
            };
            tx.execute(
                "INSERT INTO items (code, description, category_id, unit, selling_price, last_cost,
                                    created_at, created_by)
                 VALUES (?1, ?2, NULL, 'PCS', 1000, 800, '2026-12-15T00:00:00Z', 1)",
                rusqlite::params![code, description],
            )
            .unwrap();
        }
        fts::rebuild(&tx).unwrap();
        tx.commit().unwrap();
        Ok(())
    })
    .unwrap();

    let query = ItemSearchQuery {
        query: Some("clutch".into()),
        limit: 50,
        ..ItemSearchQuery::default()
    };

    let mut times: Vec<Duration> = Vec::with_capacity(SAMPLES);
    for _ in 0..SAMPLES {
        let start = Instant::now();
        db.read(|conn| {
            let tx = SqlTx::new(conn);
            let rows = tx.search(&query).expect("search");
            assert!(!rows.is_empty());
            Ok(())
        })
        .unwrap();
        times.push(start.elapsed());
    }
    times.sort();
    let p95 = times[times.len() * 95 / 100];
    eprintln!("p95 search latency over {ITEMS} items: {p95:?}");
    assert!(
        p95 < P95_THRESHOLD,
        "p95 search latency {p95:?} exceeded {P95_THRESHOLD:?}"
    );
}
