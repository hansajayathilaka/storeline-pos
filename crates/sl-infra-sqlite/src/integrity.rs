//! Integrity checks IC-1…IC-12 (data-model-overview §4, F20-FR-008).
//!
//! Implemented: IC-1 (stock balance = Σ movements), IC-3 (receivables control account =
//! Σ customer ledgers, customer by customer), IC-12 (receivables open items and
//! allocations), IC-4 (payables control account =
//! Σ open payables), IC-2 (Σ open FIFO layers
//! = on-hand, or 0 when on-hand is negative), IC-5 (balanced journal entries),
//! IC-6 (inventory control account = Σ stock value), IC-8 (no gaps in the number
//! series of posted documents), and the stock-ledger checks IC-9 (balance value
//! = FIFO value = Σ movement cents), IC-10 (consumption totals agree with the
//! movements and layers), IC-11 (unfunded settlement state) and IC-7 (commission control
//! account = Σ unpaid commission entries, F15).

use crate::db::Db;
use crate::error::Result;
use rusqlite::Connection;
use std::collections::{BTreeMap, BTreeSet};
use std::fmt;

/// Integrity check failure: one or more violations, or the check itself failed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IntegrityError(pub String);

impl fmt::Display for IntegrityError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "integrity check failed: {}", self.0)
    }
}

impl std::error::Error for IntegrityError {}

/// Run every implemented check and return `Err` listing all violations.
pub fn check_db(db: &Db) -> std::result::Result<(), IntegrityError> {
    let violations = db
        .read(violations)
        .map_err(|e| IntegrityError(e.to_string()))?;
    if violations.is_empty() {
        Ok(())
    } else {
        Err(IntegrityError(violations.join("; ")))
    }
}

/// Every violation found by the implemented checks (empty when all hold).
pub fn violations(conn: &Connection) -> Result<Vec<String>> {
    let mut v = ic1_violations(conn)?;
    v.extend(ic2_violations(conn)?);
    v.extend(ic9_violations(conn)?);
    v.extend(ic10_violations(conn)?);
    v.extend(ic5_violations(conn)?);
    v.extend(ic11_violations(conn)?);
    v.extend(ic6_violations(conn)?);
    v.extend(ic4_violations(conn)?);
    v.extend(ic7_violations(conn)?);
    v.extend(ic3_violations(conn)?);
    v.extend(ic12_violations(conn)?);
    v.extend(ic8_violations(conn)?);
    Ok(v)
}

/// IC-5: every journal entry balances (Σ debit = Σ credit, F16-BR-001) and has
/// at least two lines. The posting code checks this before it writes; this
/// check catches anything that slipped past it.
pub fn ic5_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT e.id, e.number, COALESCE(SUM(l.debit), 0), COALESCE(SUM(l.credit), 0), COUNT(l.id)
         FROM journal_entries e LEFT JOIN journal_lines l ON l.entry_id = e.id
         GROUP BY e.id, e.number
         HAVING COUNT(l.id) < 2 OR SUM(l.debit) <> SUM(l.credit)
            OR SUM(l.debit) IS NULL",
    )?;
    let rows = stmt.query_map([], |r| {
        Ok((
            r.get::<_, i64>(0)?,
            r.get::<_, String>(1)?,
            r.get::<_, i64>(2)?,
            r.get::<_, i64>(3)?,
            r.get::<_, i64>(4)?,
        ))
    })?;
    let mut violations = Vec::new();
    for row in rows {
        let (id, number, debit, credit, lines) = row?;
        violations.push(format!(
            "IC-5: entry {number} (id {id}) debit {debit} != credit {credit} over {lines} line(s)"
        ));
    }
    Ok(violations)
}

/// IC-1: `stock_balances.qty` = Σ `stock_movements.qty` per item, and every item
/// with movements has a balance row.
pub fn ic1_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT i.item_id, b.qty, COALESCE(m.total, 0)
         FROM (SELECT item_id FROM stock_balances
               UNION SELECT item_id FROM stock_movements) i
         LEFT JOIN stock_balances b ON b.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(qty) AS total FROM stock_movements GROUP BY item_id) m
                ON m.item_id = i.item_id
         WHERE b.item_id IS NULL OR b.qty <> COALESCE(m.total, 0)
         ORDER BY i.item_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let item: i64 = row.get(0)?;
        let balance: Option<i64> = row.get(1)?;
        let total: i64 = row.get(2)?;
        violations.push(match balance {
            None => format!("IC-1: item {item} has movements but no stock_balances row"),
            Some(b) => format!("IC-1: item {item} balance {b} != movement sum {total}"),
        });
    }
    Ok(violations)
}

/// IC-2: Σ `cost_layers.qty_remaining` = on-hand for every item whose on-hand
/// (`stock_balances.qty`, 0 when there is no row) is ≥ 0, and 0 for an item whose
/// on-hand is negative (the shortfall is unfunded, not in a layer).
pub fn ic2_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT i.item_id, COALESCE(b.qty, 0), COALESCE(l.remaining, 0)
         FROM (SELECT item_id FROM stock_balances
               UNION SELECT item_id FROM cost_layers) i
         LEFT JOIN stock_balances b ON b.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(qty_remaining) AS remaining
                    FROM cost_layers GROUP BY item_id) l
                ON l.item_id = i.item_id
         WHERE MAX(COALESCE(b.qty, 0), 0) <> COALESCE(l.remaining, 0)
         ORDER BY i.item_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        violations.push(format!(
            "IC-2: item {} on-hand {} != open layer qty {}",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?
        ));
    }
    Ok(violations)
}

/// IC-9: for every item, the exact balance value (`value_e4`) equals the FIFO
/// value of the open layers less the value of unfunded quantity still owed; the
/// cents `value` is that value rounded; and the cents of all its movements
/// (`total_cost + settlement_cost`) add up to `value` (F05-BR-001).
pub fn ic9_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT i.item_id, COALESCE(b.value, 0), COALESCE(b.value_e4, 0),
                COALESCE(l.e4, 0) - COALESCE(u.e4, 0), COALESCE(m.cents, 0)
         FROM (SELECT item_id FROM stock_balances
               UNION SELECT item_id FROM stock_movements
               UNION SELECT item_id FROM cost_layers) i
         LEFT JOIN stock_balances b ON b.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(qty_remaining * unit_cost * 10) AS e4
                    FROM cost_layers GROUP BY item_id) l ON l.item_id = i.item_id
         LEFT JOIN (SELECT m.item_id,
                           SUM((c.qty - COALESCE(s.settled, 0)) * c.unit_cost * 10) AS e4
                    FROM cost_layer_consumptions c
                    JOIN stock_movements m ON m.id = c.movement_id
                    LEFT JOIN (SELECT consumption_id, SUM(qty) AS settled
                               FROM unfunded_settlements GROUP BY consumption_id) s
                           ON s.consumption_id = c.id
                    WHERE c.is_unfunded = 1 AND c.qty > COALESCE(s.settled, 0)
                    GROUP BY m.item_id) u ON u.item_id = i.item_id
         LEFT JOIN (SELECT item_id, SUM(total_cost + settlement_cost) AS cents
                    FROM stock_movements GROUP BY item_id) m ON m.item_id = i.item_id
         ORDER BY i.item_id",
    )?;
    let mut rows = stmt.query([])?;
    let mut violations = Vec::new();
    while let Some(row) = rows.next()? {
        let item: i64 = row.get(0)?;
        let value: i64 = row.get(1)?;
        let value_e4: i64 = row.get(2)?;
        let expected_e4: i64 = row.get(3)?;
        let movement_cents: i64 = row.get(4)?;
        if value_e4 != expected_e4 {
            violations.push(format!(
                "IC-9: item {item} value {value_e4} e4 != layer and unfunded value {expected_e4} e4"
            ));
        }
        let rounded = sl_domain::stock::cents_of_e4(i128::from(value_e4));
        if value != rounded {
            violations.push(format!(
                "IC-9: item {item} value {value} != rounded exact value {rounded}"
            ));
        }
        if movement_cents != value {
            violations.push(format!(
                "IC-9: item {item} movement cents {movement_cents} != balance value {value}"
            ));
        }
    }
    Ok(violations)
}

/// IC-10: consumption totals agree with the movements and the layers. An issue
/// consumes exactly its quantity; an inbound's consumptions are only its
/// settlements of unfunded issues; a layer's consumptions account for every unit
/// that left it.
pub fn ic10_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT m.id, m.qty, COALESCE(SUM(c.qty), 0)
         FROM stock_movements m
         LEFT JOIN cost_layer_consumptions c ON c.movement_id = m.id
         WHERE m.qty < 0
         GROUP BY m.id, m.qty
         HAVING COALESCE(SUM(c.qty), 0) <> -m.qty
         ORDER BY m.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let qty: i64 = row.get(1)?;
        let consumed: i64 = row.get(2)?;
        violations.push(format!(
            "IC-10: movement {id} issued {} but consumed {consumed}",
            -qty
        ));
    }
    drop(rows);
    drop(stmt);

    let mut stmt = conn.prepare(
        "SELECT m.id, COALESCE(c.total, 0), COALESCE(s.total, 0)
         FROM stock_movements m
         LEFT JOIN (SELECT movement_id, SUM(qty) AS total FROM cost_layer_consumptions
                    WHERE is_unfunded = 0 GROUP BY movement_id) c ON c.movement_id = m.id
         LEFT JOIN (SELECT inbound_movement_id, SUM(qty) AS total FROM unfunded_settlements
                    GROUP BY inbound_movement_id) s ON s.inbound_movement_id = m.id
         WHERE m.qty > 0 AND COALESCE(c.total, 0) <> COALESCE(s.total, 0)
         ORDER BY m.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        violations.push(format!(
            "IC-10: inbound movement {} settled {} but its settlements record {}",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?
        ));
    }
    drop(rows);
    drop(stmt);

    let mut stmt = conn.prepare(
        "SELECT l.id, l.qty_in, l.qty_remaining, COALESCE(c.total, 0)
         FROM cost_layers l
         LEFT JOIN (SELECT layer_id, SUM(qty) AS total FROM cost_layer_consumptions
                    WHERE layer_id IS NOT NULL GROUP BY layer_id) c ON c.layer_id = l.id
         WHERE l.qty_in - l.qty_remaining <> COALESCE(c.total, 0)
         ORDER BY l.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        violations.push(format!(
            "IC-10: layer {} lost {} but its consumptions record {}",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)? - row.get::<_, i64>(2)?,
            row.get::<_, i64>(3)?
        ));
    }
    Ok(violations)
}

/// IC-11: an unfunded consumption is never settled for more than its quantity,
/// and it names the layer of its settlement exactly when it is fully settled.
pub fn ic11_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut stmt = conn.prepare(
        "SELECT c.id, c.qty, COALESCE(s.settled, 0), c.settled_by_layer_id IS NOT NULL
         FROM cost_layer_consumptions c
         LEFT JOIN (SELECT consumption_id, SUM(qty) AS settled
                    FROM unfunded_settlements GROUP BY consumption_id) s
                ON s.consumption_id = c.id
         WHERE c.is_unfunded = 1
           AND (COALESCE(s.settled, 0) > c.qty
                OR (COALESCE(s.settled, 0) = c.qty) <> (c.settled_by_layer_id IS NOT NULL))
         ORDER BY c.id",
    )?;
    let mut rows = stmt.query([])?;
    let mut violations = Vec::new();
    while let Some(row) = rows.next()? {
        violations.push(format!(
            "IC-11: unfunded consumption {} qty {} settled {} does not match its settlement state",
            row.get::<_, i64>(0)?,
            row.get::<_, i64>(1)?,
            row.get::<_, i64>(2)?
        ));
    }
    Ok(violations)
}

/// IC-6: the inventory control account (`control_kind = INVENTORY`, account
/// 1300 by default) holds exactly the FIFO value of stock (F05-FR-002, F16).
pub fn ic6_violations(conn: &Connection) -> Result<Vec<String>> {
    let gl: i64 = conn.query_row(
        "SELECT COALESCE(SUM(l.debit - l.credit), 0)
         FROM journal_lines l
         JOIN gl_accounts a ON a.id = l.account_id
         WHERE a.control_kind = 'INVENTORY'",
        [],
        |r| r.get(0),
    )?;
    let stock: i64 = conn.query_row(
        "SELECT COALESCE(SUM(value), 0) FROM stock_balances",
        [],
        |r| r.get(0),
    )?;
    Ok(if gl == stock {
        Vec::new()
    } else {
        vec![format!(
            "IC-6: inventory control account {gl} cents != stock value {stock} cents"
        )]
    })
}

/// IC-3 (F10-BR-001): the receivables control account (`control_kind = AR`) equals the
/// receivables ledger, and it does so customer by customer: each customer's
/// `ar_entries` sum equals the AR control lines journaled against that customer.
/// Allocations do not move the GL, so they do not appear here (IC-12 checks them).
/// Every credit sale's receivable also equals the amount on account of its invoice.
pub fn ic3_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut ledger: BTreeMap<Option<i64>, i64> = BTreeMap::new();
    let mut stmt =
        conn.prepare("SELECT customer_id, SUM(amount) FROM ar_entries GROUP BY customer_id")?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        ledger.insert(row.get(0)?, row.get(1)?);
    }
    drop(rows);
    drop(stmt);

    let mut gl: BTreeMap<Option<i64>, i64> = BTreeMap::new();
    let mut stmt = conn.prepare(
        "SELECT l.party_id, SUM(l.debit - l.credit)
         FROM journal_lines l
         JOIN gl_accounts a ON a.id = l.account_id
         WHERE a.control_kind = 'AR'
         GROUP BY l.party_id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        gl.insert(row.get(0)?, row.get(1)?);
    }
    drop(rows);
    drop(stmt);

    let mut out = Vec::new();
    let parties: BTreeSet<Option<i64>> = ledger.keys().chain(gl.keys()).copied().collect();
    for party in parties {
        let book = gl.get(&party).copied().unwrap_or(0);
        let open = ledger.get(&party).copied().unwrap_or(0);
        if book != open {
            out.push(match party {
                Some(id) => format!(
                    "IC-3: customer {id} ledger {open} cents != receivables control lines {book} cents"
                ),
                None => format!(
                    "IC-3: receivables control lines without a customer {book} cents != ledger {open} cents"
                ),
            });
        }
    }
    let mismatched: i64 = conn.query_row(
        "SELECT COUNT(*) FROM ar_entries e
         JOIN sales_invoices i ON i.id = e.doc_id
         WHERE e.doc_type = 'SALE' AND e.amount <> i.on_account",
        [],
        |r| r.get(0),
    )?;
    if mismatched > 0 {
        out.push(format!(
            "IC-3: {mismatched} credit sale receivable(s) differ from the invoice amount on account"
        ));
    }
    Ok(out)
}

/// IC-12 (F10-FR-011, F10-BR-003): the receivables open items are consistent with the
/// allocations. Each debit item's allocations on its side stay within 0..amount and
/// each credit item's within 0..|amount| (so no open amount is negative or larger than
/// the item); every allocation links a debit item and a credit item of one customer;
/// and each posted receipt's header equals the allocations it wrote (cash applied,
/// settlement discount).
pub fn ic12_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut out = Vec::new();
    let mut stmt = conn.prepare(
        "SELECT e.id, e.amount,
                COALESCE((SELECT SUM(a.amount) FROM ar_allocations a WHERE a.debit_entry_id = e.id), 0),
                COALESCE((SELECT SUM(a.amount) FROM ar_allocations a WHERE a.credit_entry_id = e.id), 0)
         FROM ar_entries e ORDER BY e.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let amount: i64 = row.get(1)?;
        let debit_side: i64 = row.get(2)?;
        let credit_side: i64 = row.get(3)?;
        let (side, bound) = if amount > 0 {
            (debit_side, amount)
        } else {
            (credit_side, -amount)
        };
        if !(0..=bound).contains(&side) {
            out.push(format!(
                "IC-12: ledger item {id} amount {amount} has allocations {side} outside 0..{bound}"
            ));
        }
    }
    drop(rows);
    drop(stmt);

    let bad_links: i64 = conn.query_row(
        "SELECT COUNT(*) FROM ar_allocations a
         JOIN ar_entries d ON d.id = a.debit_entry_id
         JOIN ar_entries c ON c.id = a.credit_entry_id
         WHERE d.amount <= 0 OR c.amount >= 0 OR d.customer_id <> c.customer_id",
        [],
        |r| r.get(0),
    )?;
    if bad_links > 0 {
        out.push(format!(
            "IC-12: {bad_links} allocation(s) do not link a debit and a credit item of one customer"
        ));
    }

    let mut stmt = conn.prepare(
        "SELECT r.id, r.allocated_total, r.settlement_discount,
                COALESCE((SELECT SUM(a.amount - a.discount_amount) FROM ar_allocations a
                          WHERE a.source_type = 'RECEIPT' AND a.source_id = r.id), 0),
                COALESCE((SELECT SUM(a.discount_amount) FROM ar_allocations a
                          WHERE a.source_type = 'RECEIPT' AND a.source_id = r.id), 0)
         FROM receipts r ORDER BY r.id",
    )?;
    let mut rows = stmt.query([])?;
    while let Some(row) = rows.next()? {
        let id: i64 = row.get(0)?;
        let (header_cash, header_discount): (i64, i64) = (row.get(1)?, row.get(2)?);
        let (applied_cash, applied_discount): (i64, i64) = (row.get(3)?, row.get(4)?);
        if header_cash != applied_cash || header_discount != applied_discount {
            out.push(format!(
                "IC-12: receipt {id} header applied {header_cash}/{header_discount} != allocations {applied_cash}/{applied_discount}"
            ));
        }
    }
    Ok(out)
}

/// IC-4: the payables control account (`control_kind = AP`) holds the payables
/// ledger: Σ `ap_entries.amount`. Allocations net to zero across the ledger (owed side +a,
/// settle side −a), so the open total equals the sum of the items (F12-BR-001, F13-FR-010).
pub fn ic4_violations(conn: &Connection) -> Result<Vec<String>> {
    let gl: i64 = conn.query_row(
        "SELECT COALESCE(SUM(l.credit - l.debit), 0)
         FROM journal_lines l
         JOIN gl_accounts a ON a.id = l.account_id
         WHERE a.control_kind = 'AP'",
        [],
        |r| r.get(0),
    )?;
    let open: i64 = conn.query_row(
        "SELECT COALESCE((SELECT SUM(amount) FROM ap_entries), 0)",
        [],
        |r| r.get(0),
    )?;
    Ok(if gl == open {
        Vec::new()
    } else {
        vec![format!(
            "IC-4: payables control account {gl} cents != open payables {open} cents"
        )]
    })
}

/// IC-7 (F15-BR-001, F16-BR-004): the commission payable control account (`control_kind =
/// COMMISSION`) holds the unpaid commission: Σ `commission_entries.amount` where the status is
/// PENDING or PAYABLE. Earned commission posts Dr expense / Cr payable, and a payment clears
/// the payable and marks its entries PAID, so the two sides agree.
pub fn ic7_violations(conn: &Connection) -> Result<Vec<String>> {
    let gl: i64 = conn.query_row(
        "SELECT COALESCE(SUM(l.credit - l.debit), 0)
         FROM journal_lines l
         JOIN gl_accounts a ON a.id = l.account_id
         WHERE a.control_kind = 'COMMISSION'",
        [],
        |r| r.get(0),
    )?;
    let unpaid: i64 = conn.query_row(
        "SELECT COALESCE(SUM(amount), 0) FROM commission_entries WHERE status <> 'PAID'",
        [],
        |r| r.get(0),
    )?;
    Ok(if gl == unpaid {
        Vec::new()
    } else {
        vec![format!(
            "IC-7: commission payable control account {gl} cents != unpaid commission {unpaid} cents"
        )]
    })
}

/// Number series → the document table and the statuses that hold a number.
/// Extend this list as each posting document type lands.
const NUMBERED_DOCUMENTS: &[(&str, &str, &str)] = &[
    ("INV", "sales_invoices", "status IN ('POSTED', 'VOID')"),
    ("GRN", "grns", "status IN ('POSTED', 'REVERSED')"),
    ("CNT", "stock_counts", "status = 'POSTED'"),
    ("ADJ", "stock_adjustments", "status = 'POSTED'"),
    ("PR", "purchase_returns", "status = 'POSTED'"),
    ("SB", "supplier_bills", "1 = 1"),
    (
        "SP",
        "supplier_payments",
        "status IN ('POSTED', 'REVERSED')",
    ),
    ("DEP", "bank_deposits", "status = 'POSTED'"),
    ("SCN", "supplier_notes", "kind = 'CREDIT'"),
    ("SDN", "supplier_notes", "kind = 'DEBIT'"),
    ("CP", "commission_payments", "1 = 1"),
];

/// IC-8: the numbers of posted documents in each series are contiguous and end
/// at `next_number − 1`. For a yearly series (`<prefix><YYYY>-<n>`) each year is
/// contiguous and the current year (`last_reset_year`) ends at `next_number − 1`.
pub fn ic8_violations(conn: &Connection) -> Result<Vec<String>> {
    let mut violations = Vec::new();
    for (code, table, posted) in NUMBERED_DOCUMENTS {
        let series: Option<(String, i64, String, Option<i64>)> = conn
            .query_row(
                "SELECT prefix, next_number, reset_policy, last_reset_year
                 FROM number_series WHERE code = ?1",
                [code],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
            )
            .map(Some)
            .or_else(|e| match e {
                rusqlite::Error::QueryReturnedNoRows => Ok(None),
                other => Err(other),
            })?;
        let Some((prefix, next_number, reset_policy, last_reset_year)) = series else {
            violations.push(format!("IC-8: number series {code} is missing"));
            continue;
        };
        let yearly = reset_policy == "YEARLY";

        // Numbers grouped by period (year for a yearly series, 0 otherwise).
        let mut periods: BTreeMap<i64, Vec<i64>> = BTreeMap::new();
        let sql = format!("SELECT id, number FROM {table} WHERE {posted} ORDER BY id");
        let mut stmt = conn.prepare(&sql)?;
        let mut rows = stmt.query([])?;
        while let Some(row) = rows.next()? {
            let id: i64 = row.get(0)?;
            let number: Option<String> = row.get(1)?;
            match number
                .as_deref()
                .and_then(|n| parse_number(n, &prefix, yearly))
            {
                Some((period, n)) => periods.entry(period).or_default().push(n),
                None => violations.push(format!(
                    "IC-8: {table} id {id} number {number:?} does not match series {code}"
                )),
            }
        }

        for (period, numbers) in &mut periods {
            numbers.sort_unstable();
            for pair in numbers.windows(2) {
                if pair[1] != pair[0] + 1 {
                    violations.push(format!(
                        "IC-8: series {code}{} jumps from {} to {}",
                        period_label(*period, yearly),
                        pair[0],
                        pair[1]
                    ));
                }
            }
        }

        let current_period = if yearly { last_reset_year } else { Some(0) };
        if let Some(current) = current_period
            && let Some(last) = periods.get(&current).and_then(|n| n.last())
            && *last != next_number - 1
        {
            violations.push(format!(
                "IC-8: series {code}{} last posted number {last} but next_number is {next_number}",
                period_label(current, yearly)
            ));
        }
    }
    Ok(violations)
}

fn parse_number(number: &str, prefix: &str, yearly: bool) -> Option<(i64, i64)> {
    let rest = number.strip_prefix(prefix)?;
    if yearly {
        let (year, n) = rest.split_once('-')?;
        if year.len() != 4 {
            return None;
        }
        Some((parse_digits(year)?, parse_digits(n)?))
    } else {
        Some((0, parse_digits(rest)?))
    }
}

fn parse_digits(s: &str) -> Option<i64> {
    if s.is_empty() || !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    s.parse().ok()
}

fn period_label(period: i64, yearly: bool) -> String {
    if yearly {
        format!(" year {period}")
    } else {
        String::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_number_never_and_yearly() {
        assert_eq!(parse_number("INV-000042", "INV-", false), Some((0, 42)));
        assert_eq!(
            parse_number("INV-2026-000042", "INV-", true),
            Some((2026, 42))
        );
        assert_eq!(parse_number("GRN-000001", "INV-", false), None);
        assert_eq!(parse_number("INV-00A001", "INV-", false), None);
        assert_eq!(parse_number("INV-000001", "INV-", true), None);
    }
}
