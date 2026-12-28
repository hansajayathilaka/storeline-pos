//! Migration 0044 on a version 43 database that holds repeated fitments.

#![cfg_attr(test, allow(clippy::unwrap_used, clippy::expect_used))]

use rusqlite::Connection;
use rusqlite_migration::Migrations;
use sl_infra_sqlite::migrations::MIGRATIONS;

#[test]
fn f04_br_006_migration_0044_removes_exact_repeats_and_blocks_new_ones() {
    let mut conn = Connection::open_in_memory().unwrap();
    Migrations::from_slice(&MIGRATIONS[..43])
        .to_latest(&mut conn)
        .unwrap();
    // Only the fitment rows matter here, not the items and vehicles they name.
    conn.execute_batch(
        "PRAGMA foreign_keys = OFF;
         INSERT INTO item_fitments (id, item_id, vehicle_brand_id, vehicle_model_id, is_universal)
         VALUES (1, 1, 1, 10, 0), (2, 1, 1, 10, 0), (3, 1, 1, NULL, 0), (4, 1, 1, NULL, 0),
                (5, 2, NULL, NULL, 1), (6, 2, NULL, NULL, 1), (7, 2, 1, 10, 0);",
    )
    .unwrap();

    Migrations::from_slice(MIGRATIONS)
        .to_latest(&mut conn)
        .unwrap();

    let kept: Vec<i64> = conn
        .prepare("SELECT id FROM item_fitments ORDER BY id")
        .unwrap()
        .query_map([], |r| r.get(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap();
    assert_eq!(kept, [1, 3, 5, 7]);
    let again = conn.execute(
        "INSERT INTO item_fitments (item_id, vehicle_brand_id, vehicle_model_id, is_universal)
         VALUES (1, 1, NULL, 0)",
        [],
    );
    assert!(again.is_err());
}
