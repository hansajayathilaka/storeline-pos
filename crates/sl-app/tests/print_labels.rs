//! F14 labels and F19 printing at service level (in-memory DB, fixed clock).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CompanyUpdateRequest, DocType, LabelItemQty, LabelPrintResponse, LabelTemplateUpdateRequest,
    LabelsDecodeRequest, LabelsJobFromItemsRequest, LabelsPreviewRequest, LabelsPrintRequest,
    LabelsReprintRequest, PrintPreviewRequest,
};
use sl_testkit::TestApp;

const DOT_MATRIX: i64 = 1;
const A4_SHEET: i64 = 2;

fn err_code<T: std::fmt::Debug>(r: Result<T, sl_app::AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

fn company_req(phone1: &str) -> CompanyUpdateRequest {
    CompanyUpdateRequest {
        business_name: "Sumudu Motor Spares".into(),
        proprietor: "W. A. Sumudu Perera".into(),
        address1: "No. 45, Dambulla Road".into(),
        address2: "Kurunegala".into(),
        address3: String::new(),
        phone1: phone1.into(),
        phone2: "071 555 0145".into(),
        email: String::new(),
        registration_no: String::new(),
        tax_registration_no: String::new(),
        tagline: "Dealers of Motorcycle & Three-Wheeler Parts".into(),
        document_footer: String::new(),
        row_version: None,
    }
}

fn first_item(t: &TestApp) -> i64 {
    t.sql(|c| c.query_row("SELECT id FROM items ORDER BY id LIMIT 1", [], |r| r.get(0)))
}

fn item_without_barcode(t: &TestApp) -> i64 {
    t.sql(|c| {
        c.query_row(
            "SELECT i.id FROM items i LEFT JOIN item_barcodes b ON b.item_id = i.id
             WHERE b.id IS NULL ORDER BY i.id LIMIT 1",
            [],
            |r| r.get(0),
        )
    })
}

fn create_job(t: &TestApp, ctx: &Ctx, template_id: i64, item_id: i64, qty: i64) -> i64 {
    t.app
        .labels_job_from_items(
            ctx,
            LabelsJobFromItemsRequest {
                client_request_id: format!("job-{template_id}-{item_id}-{qty}"),
                template_id,
                items: vec![LabelItemQty { item_id, qty }],
                source_type: None,
                source_id: None,
            },
        )
        .unwrap()
        .id
}

#[test]
fn f14_ac_003_next_job_starts_at_13() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 12);
    t.app
        .labels_print(
            &owner,
            LabelsPrintRequest {
                client_request_id: "print-12".into(),
                job_id: job,
                printer_profile_id: None,
                start_position: None,
            },
        )
        .unwrap();

    let next: i64 = t.sql(|c| {
        c.query_row(
            "SELECT next_position FROM label_sheet_state WHERE template_id = 1",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(next, 13);
}

#[test]
fn f14_ac_004_cashier_cannot_decode() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.create_user(&owner, "CASH1", "CASHIER", "1111");
    let cashier = t.login("CASH1", "1111").unwrap();

    assert_eq!(
        err_code(
            t.app
                .labels_decode(&cashier, LabelsDecodeRequest { code: "RBA".into() })
        ),
        ErrorCode::Forbidden
    );

    // Owner decodes.
    let decoded = t
        .app
        .labels_decode(&owner, LabelsDecodeRequest { code: "RBA".into() })
        .unwrap();
    assert_eq!(decoded.amount, 60500);
}

#[test]
fn f14_fr_007_barcode_template_generates_internal_ean() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = item_without_barcode(&t);
    create_job(&t, &owner, A4_SHEET, item, 1);

    let barcode: String = t.sql(|c| {
        c.query_row(
            "SELECT barcode FROM item_barcodes WHERE item_id = ?1 AND kind = 'INTERNAL'",
            [item],
            |r| r.get(0),
        )
    });
    assert!(barcode.starts_with('2'));
    assert_eq!(barcode.len(), 13);
}

#[test]
fn f19_fr_009_print_logged() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 1);
    t.app
        .labels_print(
            &owner,
            LabelsPrintRequest {
                client_request_id: "print-log".into(),
                job_id: job,
                printer_profile_id: None,
                start_position: None,
            },
        )
        .unwrap();

    let (doc_type, doc_id): (String, Option<i64>) = t.sql(|c| {
        c.query_row(
            "SELECT doc_type, doc_id FROM print_log ORDER BY id DESC LIMIT 1",
            [],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(doc_type, "LABEL");
    assert_eq!(doc_id, Some(job));
}

#[test]
fn f02_ac_001_phone_change_shows_on_next_preview() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    t.app
        .company_update(&owner, company_req("037 555 0145"))
        .unwrap();
    t.app
        .company_update(&owner, company_req("037 555 9999"))
        .unwrap();

    let preview = t
        .app
        .print_preview(
            &owner,
            PrintPreviewRequest {
                doc_type: DocType::Invoice,
                source: sl_contract::dto::PrintSource::Sample,
                doc_id: None,
                template_id: None,
                printer_kind: None,
            },
        )
        .unwrap();
    assert!(preview.content.contains("037 555 9999"));
    assert!(!preview.content.contains("037 555 0145"));
    assert_eq!(preview.pages, 1);
}

fn print(
    t: &TestApp,
    ctx: &Ctx,
    job: i64,
    start: Option<i64>,
    id: &str,
) -> Result<LabelPrintResponse, sl_app::AppError> {
    t.app.labels_print(
        ctx,
        LabelsPrintRequest {
            client_request_id: id.into(),
            job_id: job,
            printer_profile_id: None,
            start_position: start,
        },
    )
}

fn job_of(
    t: &TestApp,
    ctx: &Ctx,
    template: i64,
    items: Vec<(i64, i64)>,
    id: &str,
) -> Result<i64, sl_app::AppError> {
    t.app
        .labels_job_from_items(
            ctx,
            LabelsJobFromItemsRequest {
                client_request_id: id.into(),
                template_id: template,
                items: items
                    .into_iter()
                    .map(|(item_id, qty)| LabelItemQty { item_id, qty })
                    .collect(),
                source_type: None,
                source_id: None,
            },
        )
        .map(|j| j.id)
}

fn next_position(t: &TestApp, template: i64) -> Option<i64> {
    t.sql(|c| {
        c.query_row(
            "SELECT next_position FROM label_sheet_state WHERE template_id = ?1",
            [template],
            |r| r.get(0),
        )
        .map(Some)
        .or_else(|e| match e {
            rusqlite::Error::QueryReturnedNoRows => Ok(None),
            e => Err(e),
        })
    })
}

#[test]
fn f14_fr_002_label_quantities_are_capped() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    for (qty, label) in [
        (0, "zero"),
        (-3, "negative"),
        (1001, "line cap"),
        (i64::MAX, "max"),
    ] {
        let r = job_of(
            &t,
            &owner,
            DOT_MATRIX,
            vec![(item, qty)],
            &format!("cap-{label}"),
        );
        assert_eq!(err_code(r), ErrorCode::Validation, "{label}");
    }
    // Five lines of 1000 = 5000 is the most; one more label is refused.
    let items = |n: usize| (0..n).map(|_| (item, 1000)).collect::<Vec<_>>();
    assert!(job_of(&t, &owner, DOT_MATRIX, items(5), "cap-5000").is_ok());
    assert_eq!(
        err_code(job_of(&t, &owner, DOT_MATRIX, items(6), "cap-6000")),
        ErrorCode::Validation
    );
    // Overflowing sums are caught, not wrapped.
    assert_eq!(
        err_code(job_of(
            &t,
            &owner,
            DOT_MATRIX,
            vec![(item, 1000), (item, i64::MAX)],
            "cap-overflow"
        )),
        ErrorCode::Validation
    );
    // Nothing was created by the refused requests.
    let jobs: i64 = t.sql(|c| c.query_row("SELECT count(*) FROM label_jobs", [], |r| r.get(0)));
    assert_eq!(jobs, 1);
}

#[test]
fn f14_fr_004_start_position_must_be_on_the_sheet() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 2);
    for start in [0, -1, 56, i64::MAX] {
        let preview = t.app.labels_preview(
            &owner,
            LabelsPreviewRequest {
                job_id: job,
                start_position: Some(start),
            },
        );
        assert_eq!(err_code(preview), ErrorCode::Validation, "preview {start}");
        let printed = print(&t, &owner, job, Some(start), &format!("bad-start-{start}"));
        assert_eq!(err_code(printed), ErrorCode::Validation, "print {start}");
    }
    assert!(t.sink.delivered().is_empty());
    assert_eq!(next_position(&t, DOT_MATRIX), None);
}

#[test]
fn f14_fr_004_dot_matrix_job_over_one_sheet_prints_every_tag() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    // Start at 50 on a 55-position sheet: 6 tags fit, 4 more go on sheet 2.
    let job = create_job(&t, &owner, DOT_MATRIX, item, 10);
    let preview = t
        .app
        .labels_preview(
            &owner,
            LabelsPreviewRequest {
                job_id: job,
                start_position: Some(50),
            },
        )
        .unwrap();
    assert_eq!(preview.pages, 2);
    assert_eq!(preview.used_positions.len(), 10);
    assert_eq!(preview.next_position, 5);
    assert_eq!(preview.content.matches("<FF>").count(), 1);

    let done = print(&t, &owner, job, Some(50), "multi-sheet").unwrap();
    assert_eq!(done.printed_labels, 10);
    assert_eq!(done.pages, 2);
    assert_eq!(done.next_position, 5);
    assert_eq!(next_position(&t, DOT_MATRIX), Some(5));

    let out = t.sink.delivered();
    assert_eq!(out.len(), 1);
    assert_eq!(out[0].name, format!("label-job-{job}"));
    assert_eq!(out[0].pages.len(), 1, "a text stream is one payload");
    let text = String::from_utf8_lossy(&out[0].pages[0]).to_string();
    assert_eq!(
        text.matches('\u{c}').count(),
        1,
        "one form feed between sheets"
    );
    // All ten tags are in the delivered bytes.
    let code: String = t.sql(|c| {
        c.query_row("SELECT code FROM items ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    });
    assert_eq!(text.matches(code.as_str()).count(), 10);
}

#[test]
fn f14_fr_004_a4_print_honours_start_position_and_pages() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, A4_SHEET, item, 3);
    let done = print(&t, &owner, job, Some(13), "a4-13").unwrap();
    assert_eq!(done.pages, 1);
    assert_eq!(done.next_position, 16);
    assert_eq!(next_position(&t, A4_SHEET), Some(16));
    let svg = String::from_utf8(t.sink.delivered()[0].pages[0].clone()).unwrap();
    // Position 13 is row 5 (y = 15 + 4 * 35); nothing is drawn above it.
    assert!(svg.contains("y=\"155\" width=\"60\""));
    assert!(!svg.contains("y=\"120\" width=\"60\""));
    assert_eq!(t.sink.delivered()[0].name, format!("label-job-{job}"));

    // 24 cells per page: starting at 23 with 5 labels needs two pages.
    let job2 = create_job(&t, &owner, A4_SHEET, item, 5);
    let done2 = print(&t, &owner, job2, Some(23), "a4-23").unwrap();
    assert_eq!(done2.pages, 2);
    assert_eq!(done2.printed_labels, 5);
    assert_eq!(done2.next_position, 4);

    // Every page is delivered, each as its own standalone SVG document.
    let delivered = t.sink.delivered();
    assert_eq!(delivered.len(), 2);
    let pages = &delivered[1].pages;
    assert_eq!(pages.len(), 2, "one payload per A4 page");
    for page in pages {
        let svg = String::from_utf8(page.clone()).unwrap();
        assert!(svg.starts_with("<svg "), "{svg:.40}");
        assert!(svg.ends_with("</svg>"));
        assert_eq!(svg.matches("<svg ").count(), 1, "one root per page");
        assert_eq!(svg.matches("</svg>").count(), 1);
    }
}

#[test]
fn f14_fr_006_failed_delivery_does_not_mark_printed_or_advance() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 12);

    t.sink.set_failing(true);
    let failed = print(&t, &owner, job, None, "print-fail");
    assert_eq!(err_code(failed), ErrorCode::PrintFailed);
    let (status, printed_at): (String, Option<String>) = t.sql(|c| {
        c.query_row(
            "SELECT status, printed_at FROM label_jobs WHERE id = ?1",
            [job],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    });
    assert_eq!(status, "DRAFT");
    assert_eq!(printed_at, None);
    assert_eq!(next_position(&t, DOT_MATRIX), None);
    let log: Vec<(String, bool)> = t.sql(|c| {
        let mut s = c.prepare("SELECT status, is_reprint FROM print_log ORDER BY id")?;
        s.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1)))?
            .collect()
    });
    assert_eq!(log, [("FAILED".to_string(), false)]);

    // The printer is back: the same job prints, with a new request id.
    t.sink.set_failing(false);
    let ok = print(&t, &owner, job, None, "print-retry").unwrap();
    assert_eq!(ok.next_position, 13);
    assert_eq!(next_position(&t, DOT_MATRIX), Some(13));
    assert_eq!(t.sink.delivered().len(), 1);
}

#[test]
fn f14_fr_006_failed_reprint_is_logged_as_a_reprint() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 12);
    print(&t, &owner, job, None, "print-ok").unwrap();

    t.sink.set_failing(true);
    let failed = t
        .app
        .labels_reprint(&owner, LabelsReprintRequest { job_id: job });
    assert_eq!(err_code(failed), ErrorCode::PrintFailed);

    // The original print is a normal OK row; the failed reprint is a FAILED reprint.
    let log: Vec<(String, bool)> = t.sql(|c| {
        let mut s = c.prepare("SELECT status, is_reprint FROM print_log ORDER BY id")?;
        s.query_map([], |r| Ok((r.get(0)?, r.get::<_, i64>(1)? == 1)))?
            .collect()
    });
    assert_eq!(
        log,
        [("OK".to_string(), false), ("FAILED".to_string(), true)]
    );
}

#[test]
fn f14_fr_006_printed_job_cannot_be_printed_again() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 12);
    print(&t, &owner, job, None, "first").unwrap();
    // Same request id: the stored answer, no second print.
    assert!(print(&t, &owner, job, None, "first").is_ok());
    // A new request id for a printed job is refused (use reprint).
    assert_eq!(
        err_code(print(&t, &owner, job, None, "second")),
        ErrorCode::Conflict
    );
    assert_eq!(next_position(&t, DOT_MATRIX), Some(13));
    let first_prints: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM print_log WHERE is_reprint = 0 AND status = 'OK'",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(first_prints, 1);
    assert_eq!(t.sink.delivered().len(), 1);
}

#[test]
fn f14_fr_006_reprint_lays_out_from_the_saved_start_position() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    // An unprinted job cannot be reprinted.
    let draft = create_job(&t, &owner, DOT_MATRIX, item, 3);
    assert_eq!(
        err_code(
            t.app
                .labels_reprint(&owner, LabelsReprintRequest { job_id: draft })
        ),
        ErrorCode::Conflict
    );

    // Print from position 8, then print another job so the sheet state moves on.
    print(&t, &owner, draft, Some(8), "p8").unwrap();
    let other = create_job(&t, &owner, DOT_MATRIX, item, 2);
    print(&t, &owner, other, None, "p-other").unwrap();
    let state = next_position(&t, DOT_MATRIX);

    let saved: i64 = t.sql(|c| {
        c.query_row(
            "SELECT start_position FROM label_jobs WHERE id = ?1",
            [draft],
            |r| r.get(0),
        )
    });
    assert_eq!(saved, 8);

    let again = t
        .app
        .labels_reprint(&owner, LabelsReprintRequest { job_id: draft })
        .unwrap();
    assert_eq!(again.printed_labels, 3);
    assert_eq!(again.next_position, 11);
    let delivered = t.sink.delivered();
    assert_eq!(delivered.len(), 3);
    assert!(
        delivered[2]
            .name
            .starts_with(&format!("label-job-{draft}-reprint-"))
    );
    // Same layout as the first print, byte for byte.
    assert_eq!(delivered[2].pages, delivered[0].pages);
    // A reprint does not move the sheet state, and is logged as a reprint.
    assert_eq!(next_position(&t, DOT_MATRIX), state);
    let reprints: i64 = t.sql(|c| {
        c.query_row(
            "SELECT count(*) FROM print_log WHERE is_reprint = 1",
            [],
            |r| r.get(0),
        )
    });
    assert_eq!(reprints, 1);
}

#[test]
fn f14_fr_006_reprint_after_sheet_shrank_starts_over_instead_of_failing() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let item = first_item(&t);
    // 24 cells per page; start at 23 with 5 labels (two pages).
    let job = create_job(&t, &owner, A4_SHEET, item, 5);
    print(&t, &owner, job, Some(23), "a4-23-shrink").unwrap();

    // The owner shrinks the sheet to 2 x 2 = 4 cells: the saved start 23 is off it.
    t.app
        .label_templates_update(
            &owner,
            LabelTemplateUpdateRequest {
                id: A4_SHEET,
                name: None,
                layout: Some(serde_json::json!({"rows": 2, "columns": 2})),
                is_default: None,
            },
        )
        .unwrap();

    let again = t
        .app
        .labels_reprint(&owner, LabelsReprintRequest { job_id: job })
        .expect("reprint must not fail with OUT_OF_RANGE");
    assert_eq!(again.printed_labels, 5);
    assert_eq!(again.pages, 2, "5 labels from cell 1 on 4-cell sheets");
    assert_eq!(t.sink.delivered().last().unwrap().pages.len(), 2);
}

#[test]
fn f14_fr_003_template_update_validates_layout() {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    let update = |id: i64, layout: serde_json::Value| {
        t.app.label_templates_update(
            &owner,
            LabelTemplateUpdateRequest {
                id,
                name: None,
                layout: Some(layout),
                is_default: None,
            },
        )
    };
    for bad in [
        serde_json::json!([]),
        serde_json::json!({"positions_per_sheet": 0}),
        serde_json::json!({"positions_per_sheet": "55"}),
        serde_json::json!({"positions_per_sheet": 100000}),
        serde_json::json!({"tags_across": 0}),
        serde_json::json!({"lines_per_tag": 9}),
        serde_json::json!({"tag_width": -1}),
    ] {
        assert_eq!(
            err_code(update(DOT_MATRIX, bad.clone())),
            ErrorCode::Validation,
            "{bad}"
        );
    }
    for bad in [
        serde_json::json!({"rows": 0}),
        serde_json::json!({"columns": 99}),
        serde_json::json!({"label_width_mm": 0}),
        serde_json::json!({"margins_mm": [1, 2, 3]}),
        serde_json::json!({"fields": "code"}),
    ] {
        assert_eq!(
            err_code(update(A4_SHEET, bad.clone())),
            ErrorCode::Validation,
            "{bad}"
        );
    }
    assert_eq!(
        err_code(update(3, serde_json::json!({"width_chars": 5}))),
        ErrorCode::Validation
    );
    // A good layout is accepted and used.
    let ok = update(
        DOT_MATRIX,
        serde_json::json!({"positions_per_sheet": 20, "tags_across": 5}),
    )
    .unwrap();
    assert_eq!(ok.layout["positions_per_sheet"], 20);
    let item = first_item(&t);
    let job = create_job(&t, &owner, DOT_MATRIX, item, 22);
    let done = print(&t, &owner, job, None, "small-sheet").unwrap();
    assert_eq!(done.pages, 2);
    assert_eq!(done.next_position, 3);
}

#[test]
fn f19_fr_001_invoice_preview_page_count_follows_the_document() {
    let t = TestApp::new();
    let (owner, _) = t.setup_owner();
    let preview = t
        .app
        .print_preview(
            &owner,
            PrintPreviewRequest {
                doc_type: DocType::Invoice,
                source: sl_contract::dto::PrintSource::Sample,
                doc_id: None,
                template_id: None,
                printer_kind: None,
            },
        )
        .unwrap();
    assert_eq!(
        usize::try_from(preview.pages).unwrap(),
        preview
            .content
            .split("<FF>")
            .filter(|p| !p.trim().is_empty())
            .count()
            .max(1)
    );
}
