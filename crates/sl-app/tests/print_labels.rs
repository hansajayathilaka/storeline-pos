//! F14 labels and F19 printing at service level (in-memory DB, fixed clock).

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::Ctx;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CompanyUpdateRequest, DocType, LabelItemQty, LabelsDecodeRequest, LabelsJobFromItemsRequest,
    LabelsPrintRequest, PrintPreviewRequest,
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
                template_id: None,
            },
        )
        .unwrap();
    assert!(preview.content.contains("037 555 9999"));
    assert!(!preview.content.contains("037 555 0145"));
    assert_eq!(preview.pages, 1);
}
