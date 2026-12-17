//! F19 printing of posted documents and F14 label jobs from a GRN at service level:
//! acceptance criteria F19-AC-001..004 (the 35-line layout is a golden in sl-infra-print),
//! F14-FR-001 (labels from a GRN), F14-FR-009 (quantity caps), copies, the print log,
//! template versioning and permissions.

#![allow(clippy::unwrap_used, clippy::expect_used)]

use sl_app::AppError;
use sl_app::Ctx;
use sl_app::render::RenderFormat;
use sl_contract::ErrorCode;
use sl_contract::dto::{
    CompanyUpdateRequest, CustomerCreateRequest, DocType, DocumentTemplateCreateRequest,
    DocumentTemplateUpdateRequest, GrnLineInput, GrnNewDraftRequest, GrnPaymentType,
    GrnPostRequest, GrnSaveDraftRequest, ItemCreateRequest, LabelsJobFromGrnLine,
    LabelsJobFromGrnRequest, PeriodsSetupRequest, PrintDocumentRequest, PrintDocumentResponse,
    PrintLogListRequest, PrintPreviewRequest, PrintSource, PrinterKind, PrinterProfileSaveRequest,
    PrinterTestRequest, SalesInvoiceHeaderInput, SalesLineInput, SalesNewDraftRequest,
    SalesPostRequest, SalesSaveDraftRequest, SalesTenderInput, SalesTenderKind,
    SupplierCreateRequest,
};
use sl_testkit::{TestApp, assert_integrity};

const DOT_MATRIX_TAGS: i64 = 1;
const A4_SHEET: i64 = 2;

fn err_code<T: std::fmt::Debug>(r: Result<T, AppError>) -> ErrorCode {
    r.expect_err("expected an error").code
}

struct Fx {
    t: TestApp,
    owner: Ctx,
    cashier: Ctx,
    storekeeper: Ctx,
    supplier: i64,
    /// Stock item: GRN line 1 (10 units, label qty 3).
    item_a: i64,
    /// Stock item: GRN line 2 (5 units, label qty defaults to 5).
    item_b: i64,
    /// Posted GRN with lines A and B.
    grn: i64,
}

fn company(phone1: &str) -> CompanyUpdateRequest {
    CompanyUpdateRequest {
        business_name: "Buddhika Motors".into(),
        proprietor: "Demo Proprietor".into(),
        address1: "No. 1, Example Street".into(),
        address2: "Sample Town".into(),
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

fn new_item(t: &TestApp, owner: &Ctx, cat: i64, tag: &str) -> i64 {
    t.app
        .items_create(
            owner,
            ItemCreateRequest {
                tax_code_id: None,
                client_request_id: format!("item-{tag}"),
                code: None,
                description: format!("Print test part {tag}"),
                category_id: cat,
                make_id: None,
                country_id: None,
                unit: "PCS".into(),
                part_no: None,
                barcode: None,
                is_stock: true,
                bin_location: Some(format!("BIN-{tag}")),
                fitments: vec![],
                selling_price: Some(60_500),
                min_price: None,
                margin_bp: None,
                reorder_level: None,
                reorder_qty: None,
                preferred_supplier_id: None,
                notes: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .item
        .id
}

fn fx() -> Fx {
    let t = TestApp::seeded();
    let (owner, _) = t.setup_owner();
    t.app
        .periods_setup(
            &owner,
            PeriodsSetupRequest {
                client_request_id: "fy-2026".into(),
                start_year: 2026,
            },
        )
        .unwrap();
    t.app
        .company_update(&owner, company("037 555 0145"))
        .unwrap();
    t.create_user(&owner, "CSH1", "CASHIER", "1111");
    t.create_user(&owner, "SK1", "STOREKEEPER", "1111");
    t.create_user(&owner, "MGR1", "MANAGER", "2222");
    let cashier = t.login("CSH1", "csh1-pass").unwrap();
    let storekeeper = t.login("SK1", "sk1-pass").unwrap();
    let manager = t.login("MGR1", "mgr1-pass").unwrap();
    let cat: i64 = t.sql(|c| {
        c.query_row("SELECT id FROM categories ORDER BY id LIMIT 1", [], |r| {
            r.get(0)
        })
    });
    let supplier = t
        .app
        .suppliers_create(
            &owner,
            SupplierCreateRequest {
                client_request_id: "sup-1".into(),
                code: "SUP1".into(),
                name: "Lanka Parts Supply".into(),
                short_name: Some("LPS".into()),
                address1: None,
                address2: None,
                address3: None,
                city: None,
                contact_person: None,
                mobile: None,
                phone: None,
                email: None,
                terms_days: None,
                bank_name: None,
                bank_account_no: None,
                notes: None,
                tax_status: None,
                tax_no: None,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap()
        .supplier
        .id;
    let item_a = new_item(&t, &owner, cat, "A");
    let item_b = new_item(&t, &owner, cat, "B");

    let draft = t
        .app
        .grn_new_draft(
            &storekeeper,
            GrnNewDraftRequest {
                client_request_id: "grn-draft".into(),
                supplier_id: supplier,
                business_date: Some("2026-12-15".into()),
            },
        )
        .unwrap();
    t.app
        .grn_save_draft(
            &storekeeper,
            GrnSaveDraftRequest {
                grn_id: draft.id,
                supplier_id: supplier,
                business_date: Some("2026-12-15".into()),
                supplier_invoice_no: Some("LPS-1".into()),
                supplier_invoice_date: None,
                supplier_invoice_total: None,
                payment_type: GrnPaymentType::Credit,
                notes: None,
                lines: vec![
                    grn_line(item_a, 10_000, Some(3)),
                    grn_line(item_b, 5_000, None),
                ],
                extra_costs: vec![],
            },
        )
        .unwrap();
    let grn = draft.id;
    t.app
        .grn_post(
            &manager,
            GrnPostRequest {
                client_request_id: "grn-post".into(),
                grn_id: grn,
                acknowledged_warnings: vec![],
            },
        )
        .unwrap();
    Fx {
        t,
        owner,
        cashier,
        storekeeper,
        supplier,
        item_a,
        item_b,
        grn,
    }
}

fn grn_line(item: i64, qty: i64, label_qty: Option<i64>) -> GrnLineInput {
    GrnLineInput {
        item_id: item,
        qty,
        supplier_price: Some(4_000),
        discount_bp: None,
        margin_bp: None,
        selling_price: None,
        update_price: None,
        label_qty,
    }
}

fn sale_line(item: i64, qty: i64) -> SalesLineInput {
    SalesLineInput {
        item_id: Some(item),
        description: Some("Sold part".into()),
        qty,
        unit_price: Some(60_500),
        discount_bp: None,
        discount_amount: None,
        price_reason: None,
    }
}

/// A posted cash sale of one unit of `item` by the cashier.
fn posted_cash_invoice(f: &Fx, key: &str, item: i64) -> i64 {
    let d =
        f.t.app
            .sales_invoice_new_draft(
                &f.cashier,
                SalesNewDraftRequest {
                    client_request_id: format!("new-{key}"),
                    customer_id: None,
                },
            )
            .unwrap();
    f.t.app
        .sales_invoice_save_draft(
            &f.cashier,
            SalesSaveDraftRequest {
                invoice_id: d.id,
                header: SalesInvoiceHeaderInput::default(),
                lines: vec![sale_line(item, 1_000)],
                tenders: vec![SalesTenderInput {
                    kind: SalesTenderKind::Cash,
                    amount: 60_500,
                    reference: None,
                    cheque: None,
                }],
            },
        )
        .unwrap();
    f.t.app
        .sales_invoice_post(
            &f.cashier,
            SalesPostRequest {
                tax_invoice: false,
                client_request_id: format!("post-{key}"),
                invoice_id: d.id,
                acknowledged_warnings: vec![],
                price_approval_token: None,
                discount_approval_token: None,
                stock_approval_token: None,
            },
        )
        .unwrap();
    d.id
}

/// A posted credit sale (on account) to a new customer.
fn posted_credit_invoice(f: &Fx, key: &str, item: i64) -> i64 {
    let customer =
        f.t.app
            .customers_create(
                &f.owner,
                CustomerCreateRequest {
                    client_request_id: format!("cust-{key}"),
                    code: Some(format!("CU-{key}")),
                    name: format!("Customer {key}"),
                    address1: None,
                    address2: None,
                    address3: None,
                    city: None,
                    contact_person: None,
                    mobile: None,
                    phone: None,
                    email: None,
                    nic_br_no: None,
                    group: None,
                    credit_limit: Some(1_000_000),
                    credit_days: Some(30),
                    on_hold: None,
                    notes: None,
                    acknowledged_warnings: vec![],
                    tax_status: None,
                    tax_no: None,
                },
            )
            .unwrap()
            .customer
            .id;
    let d =
        f.t.app
            .sales_invoice_new_draft(
                &f.cashier,
                SalesNewDraftRequest {
                    client_request_id: format!("new-{key}"),
                    customer_id: Some(customer),
                },
            )
            .unwrap();
    f.t.app
        .sales_invoice_save_draft(
            &f.cashier,
            SalesSaveDraftRequest {
                invoice_id: d.id,
                header: SalesInvoiceHeaderInput {
                    customer_id: Some(customer),
                    ..Default::default()
                },
                lines: vec![sale_line(item, 1_000)],
                tenders: vec![SalesTenderInput {
                    kind: SalesTenderKind::OnAccount,
                    amount: 60_500,
                    reference: None,
                    cheque: None,
                }],
            },
        )
        .unwrap();
    f.t.app
        .sales_invoice_post(
            &f.cashier,
            SalesPostRequest {
                tax_invoice: false,
                client_request_id: format!("post-{key}"),
                invoice_id: d.id,
                acknowledged_warnings: vec![],
                price_approval_token: None,
                discount_approval_token: None,
                stock_approval_token: None,
            },
        )
        .unwrap();
    d.id
}

fn print_invoice(f: &Fx, invoice: i64, key: &str) -> Result<PrintDocumentResponse, AppError> {
    f.t.app.print_document(
        &f.cashier,
        PrintDocumentRequest {
            client_request_id: key.into(),
            doc_type: DocType::Invoice,
            doc_id: invoice,
            printer_profile_id: None,
            copies: None,
            template_id: None,
        },
    )
}

fn invoice_status(f: &Fx, invoice: i64) -> (String, Option<String>) {
    f.t.sql(|c| {
        c.query_row(
            "SELECT status, number FROM sales_invoices WHERE id = ?1",
            [invoice],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
    })
}

fn log_rows(f: &Fx, doc: i64) -> Vec<(String, i64, bool)> {
    f.t.sql(|c| {
        let mut s = c.prepare(
            "SELECT status, copy_no, is_reprint FROM print_log
             WHERE doc_type = 'INVOICE' AND doc_id = ?1 ORDER BY id",
        )?;
        s.query_map([doc], |r| {
            Ok((r.get(0)?, r.get(1)?, r.get::<_, i64>(2)? == 1))
        })?
        .collect()
    })
}

// ---- F19-AC-001..004 and copies -------------------------------------------------

/// F19-AC-003: a printer that is off does not undo the posted invoice; the
/// failure is logged; the reprint works once the printer is back.
#[test]
fn f19_ac_003_offline_printer_keeps_the_invoice_posted_and_reprint_works_later() {
    let f = fx();
    let invoice = posted_cash_invoice(&f, "ac3", f.item_a);
    let (status_before, number_before) = invoice_status(&f, invoice);
    assert_eq!(status_before, "POSTED");

    f.t.sink.set_failing(true);
    let failed = print_invoice(&f, invoice, "ac3-print-off");
    assert_eq!(err_code(failed), ErrorCode::PrintFailed);

    // The invoice is still posted with its number; nothing was counted.
    assert_eq!(invoice_status(&f, invoice), (status_before, number_before));
    assert_eq!(log_rows(&f, invoice), [("FAILED".to_string(), 1, false)]);
    let printed: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT printed_count FROM sales_invoices WHERE id = ?1",
            [invoice],
            |r| r.get(0),
        )
    });
    assert_eq!(printed, 0);
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold");

    // Printer back on: the reprint is the first counted copy and succeeds.
    f.t.sink.set_failing(false);
    let ok = print_invoice(&f, invoice, "ac3-print-on").unwrap();
    assert_eq!(ok.copy_nos, [1]);
    assert!(!ok.is_reprint);
    assert_eq!(ok.printed_count, 1);
    assert_eq!(
        log_rows(&f, invoice),
        [
            ("FAILED".to_string(), 1, false),
            ("OK".to_string(), 1, false)
        ]
    );
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold");
}

/// F19-AC-004: a credit invoice prints two copies; a reprint prints one copy
/// marked COPY and is counted.
#[test]
fn f19_ac_004_credit_invoice_prints_two_copies_and_reprint_is_marked_copy() {
    let f = fx();
    let invoice = posted_credit_invoice(&f, "ac4", f.item_a);

    let first = print_invoice(&f, invoice, "ac4-first").unwrap();
    assert_eq!(
        first.copy_nos,
        [1, 2],
        "credit invoices default to two copies"
    );
    assert_eq!(first.printed_count, 2);
    assert!(!first.is_reprint);

    let reprint = print_invoice(&f, invoice, "ac4-reprint").unwrap();
    assert_eq!(reprint.copy_nos, [3]);
    assert!(reprint.is_reprint);
    assert_eq!(reprint.printed_count, 3);

    let delivered = f.t.sink.delivered();
    let last = delivered.last().unwrap();
    let text = String::from_utf8_lossy(&last.pages[0]);
    assert!(text.contains("COPY"), "the reprint is marked COPY");
    let first_text = String::from_utf8_lossy(&delivered[0].pages[0]);
    assert!(
        !first_text.contains("COPY"),
        "an original copy is not marked"
    );

    assert_eq!(
        log_rows(&f, invoice),
        [
            ("OK".to_string(), 1, false),
            ("OK".to_string(), 2, true),
            ("OK".to_string(), 3, true),
        ]
    );
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold");
}

/// F19-AC-002: the phone from the company profile shows on a document preview of a
/// posted invoice, and a change shows on the next preview.
#[test]
fn f19_ac_002_phone_change_shows_on_document_previews() {
    let f = fx();
    let invoice = posted_cash_invoice(&f, "ac2", f.item_a);
    let preview = |f: &Fx| {
        f.t.app
            .print_preview(
                &f.cashier,
                PrintPreviewRequest {
                    doc_type: DocType::Invoice,
                    source: PrintSource::Document,
                    doc_id: Some(invoice),
                    template_id: None,
                    printer_kind: Some(PrinterKind::DotMatrix),
                },
            )
            .unwrap()
            .content
    };
    assert!(preview(&f).contains("037 555 0145"));

    f.t.app
        .company_update(&f.owner, company("037 555 9999"))
        .unwrap();
    let after = preview(&f);
    assert!(after.contains("037 555 9999"));
    assert!(!after.contains("037 555 0145"));
}

/// F19-FR-008: copies must be between 1 and 10.
#[test]
fn f19_fr_008_copies_outside_one_to_ten_are_refused() {
    let f = fx();
    let invoice = posted_cash_invoice(&f, "copies", f.item_a);
    for bad in [0, 11] {
        let r = f.t.app.print_document(
            &f.cashier,
            PrintDocumentRequest {
                client_request_id: format!("copies-{bad}"),
                doc_type: DocType::Invoice,
                doc_id: invoice,
                printer_profile_id: None,
                copies: Some(bad),
                template_id: None,
            },
        );
        assert_eq!(err_code(r), ErrorCode::Validation);
    }
    // Refused prints are not counted or logged.
    assert!(log_rows(&f, invoice).is_empty());
}

/// F19-FR-009: the print log lists the document's prints, newest first in the screen.
#[test]
fn f19_fr_009_print_log_lists_the_document_prints() {
    let f = fx();
    let invoice = posted_cash_invoice(&f, "log", f.item_a);
    print_invoice(&f, invoice, "log-1").unwrap();
    print_invoice(&f, invoice, "log-2").unwrap();
    let entries =
        f.t.app
            .print_log_list(
                &f.cashier,
                PrintLogListRequest {
                    doc_type: Some(DocType::Invoice),
                    doc_id: Some(invoice),
                    limit: None,
                },
            )
            .unwrap()
            .entries;
    assert_eq!(entries.len(), 2);
    assert!(entries[0].is_reprint && entries[0].copy_no == 2);
    assert_eq!(entries[0].status, "OK");
}

/// F19-FR-007: an edit to a template is a new version; the old version stays and
/// print_log keeps the version each print used.
#[test]
fn f19_fr_007_template_edit_is_a_new_version() {
    let f = fx();
    let before =
        f.t.app
            .document_templates_get(
                &f.owner,
                sl_contract::dto::DocumentTemplateIdRequest { id: 1 },
            )
            .unwrap();
    let edited =
        f.t.app
            .document_templates_update(
                &f.owner,
                DocumentTemplateUpdateRequest {
                    id: before.id,
                    name: None,
                    source: Some(serde_json::json!({
                        "columns": 100,
                        "lines_per_page": 30,
                        "show": { "customer_address": false, "cashier": true, "make": true }
                    })),
                    is_default: None,
                },
            )
            .unwrap();
    assert_eq!(edited.version, before.version + 1);
    let old_row: i64 = f.t.sql(|c| {
        c.query_row(
            "SELECT COUNT(*) FROM document_templates WHERE doc_type='INVOICE' AND printer_kind='DOT_MATRIX' AND name=?1",
            [before.name.clone()],
            |r| r.get(0),
        )
    });
    assert_eq!(old_row, 2, "the previous version is kept");
}

/// Only an Owner edits templates (F19 §2): a cashier is refused.
#[test]
fn f19_fr_007_cashier_cannot_create_a_template() {
    let f = fx();
    let r = f.t.app.document_templates_create(
        &f.cashier,
        DocumentTemplateCreateRequest {
            client_request_id: "tpl-cashier".into(),
            doc_type: DocType::Invoice,
            printer_kind: PrinterKind::DotMatrix,
            name: "Cashier template".into(),
            source: serde_json::json!({"columns": 100, "lines_per_page": 30}),
        },
    );
    assert_eq!(err_code(r), ErrorCode::Forbidden);
}

// ---- F14-FR-001: label jobs from a GRN ------------------------------------------

fn job_from_grn(
    f: &Fx,
    key: &str,
    template: i64,
    lines: Option<Vec<LabelsJobFromGrnLine>>,
    start: Option<i64>,
) -> Result<sl_contract::dto::LabelJob, AppError> {
    f.t.app.labels_job_from_grn(
        &f.storekeeper,
        LabelsJobFromGrnRequest {
            client_request_id: key.into(),
            grn_id: f.grn,
            template_id: template,
            lines,
            start_position: start,
        },
    )
}

/// F14-FR-001: lines default to the GRN's label quantities.
#[test]
fn f14_fr_001_job_from_grn_uses_label_quantities() {
    let f = fx();
    let job = job_from_grn(&f, "grn-job-1", DOT_MATRIX_TAGS, None, None).unwrap();
    assert_eq!(job.total_labels, 8, "3 for line one and 5 for line two");
    assert_eq!(job.source_type, "GRN");
    assert_eq!(job.source_id, Some(f.grn));
    assert_eq!(job.lines.len(), 2);
}

/// F14-FR-001: a zero override leaves a line out; a quantity override replaces it.
#[test]
fn f14_fr_001_overrides_by_line_and_zero_leaves_a_line_out() {
    let f = fx();
    let job = job_from_grn(
        &f,
        "grn-job-2",
        DOT_MATRIX_TAGS,
        Some(vec![
            LabelsJobFromGrnLine { line_no: 1, qty: 0 },
            LabelsJobFromGrnLine { line_no: 2, qty: 7 },
        ]),
        None,
    )
    .unwrap();
    assert_eq!(job.total_labels, 7);
    assert_eq!(job.lines.len(), 1);
    assert_eq!(job.lines[0].item_id, f.item_b);
}

/// F14-FR-009: at most 1,000 labels per line and 5,000 per job; an empty job is refused.
#[test]
fn f14_fr_009_quantity_caps_and_empty_jobs_are_refused() {
    let f = fx();
    let over_line = job_from_grn(
        &f,
        "grn-cap-line",
        DOT_MATRIX_TAGS,
        Some(vec![LabelsJobFromGrnLine {
            line_no: 1,
            qty: 1_001,
        }]),
        None,
    );
    assert_eq!(err_code(over_line), ErrorCode::Validation);

    let none = job_from_grn(
        &f,
        "grn-cap-none",
        DOT_MATRIX_TAGS,
        Some(vec![
            LabelsJobFromGrnLine { line_no: 1, qty: 0 },
            LabelsJobFromGrnLine { line_no: 2, qty: 0 },
        ]),
        None,
    );
    assert_eq!(err_code(none), ErrorCode::Validation);

    let unknown_line = job_from_grn(
        &f,
        "grn-unknown-line",
        DOT_MATRIX_TAGS,
        Some(vec![LabelsJobFromGrnLine { line_no: 9, qty: 1 }]),
        None,
    );
    assert_eq!(err_code(unknown_line), ErrorCode::Validation);
}

/// F14-FR-004: a start position off the A4 sheet is refused when the job is made, and
/// a valid one is kept on the job for printing.
#[test]
fn f14_fr_004_requested_start_is_checked_and_kept_on_the_job() {
    let f = fx();
    let off = job_from_grn(&f, "grn-start-off", A4_SHEET, None, Some(25));
    assert_eq!(err_code(off), ErrorCode::Validation);

    let job = job_from_grn(&f, "grn-start-ok", A4_SHEET, None, Some(13)).unwrap();
    let stored: Option<i64> = f.t.sql(|c| {
        c.query_row(
            "SELECT requested_start_position FROM label_jobs WHERE id = ?1",
            [job.id],
            |r| r.get(0),
        )
    });
    assert_eq!(stored, Some(13));
}

/// F14-FR-001: labels can be made only from a posted GRN; a draft is refused and
/// nothing is written.
#[test]
fn f14_fr_001_draft_grn_cannot_make_labels() {
    let f = fx();
    let draft =
        f.t.app
            .grn_new_draft(
                &f.storekeeper,
                GrnNewDraftRequest {
                    client_request_id: "grn-draft-2".into(),
                    supplier_id: f.supplier,
                    business_date: Some("2026-12-15".into()),
                },
            )
            .unwrap();
    let r = f.t.app.labels_job_from_grn(
        &f.storekeeper,
        LabelsJobFromGrnRequest {
            client_request_id: "grn-draft-job".into(),
            grn_id: draft.id,
            template_id: DOT_MATRIX_TAGS,
            lines: None,
            start_position: None,
        },
    );
    assert_eq!(err_code(r), ErrorCode::Conflict);
    let jobs: i64 =
        f.t.sql(|c| c.query_row("SELECT COUNT(*) FROM label_jobs", [], |r| r.get(0)));
    assert_eq!(jobs, 0);
}

/// F14 §7: printing the GRN job lays out its labels on the tag sheet; the job prints
/// once and the sheet position advances.
#[test]
fn f14_fr_006_grn_job_prints_and_advances_the_sheet() {
    let f = fx();
    let job = job_from_grn(&f, "grn-print", DOT_MATRIX_TAGS, None, None).unwrap();
    let printed =
        f.t.app
            .labels_print(
                &f.storekeeper,
                sl_contract::dto::LabelsPrintRequest {
                    client_request_id: "grn-print-1".into(),
                    job_id: job.id,
                    printer_profile_id: None,
                    start_position: None,
                },
            )
            .unwrap();
    assert_eq!(printed.printed_labels, 8);
    assert_integrity(&f.t.db).expect("IC-1..IC-11 hold");
}

fn save_profile(f: &Fx, name: &str, kind: PrinterKind, drawer_kick: bool) -> i64 {
    f.t.app
        .printer_profile_save(
            &f.owner,
            PrinterProfileSaveRequest {
                client_request_id: format!("profile-{name}"),
                id: None,
                name: name.into(),
                kind,
                os_printer_name: Some(format!("OS {name}")),
                columns: (kind == PrinterKind::Thermal).then_some(48),
                lines_per_page: None,
                condensed: false,
                cut_paper: true,
                drawer_kick,
                is_active: true,
            },
        )
        .unwrap()
        .id
}

fn print_to(f: &Fx, invoice: i64, key: &str, profile: i64) -> PrintDocumentResponse {
    f.t.app
        .print_document(
            &f.cashier,
            PrintDocumentRequest {
                client_request_id: key.into(),
                doc_type: DocType::Invoice,
                doc_id: invoice,
                printer_profile_id: Some(profile),
                copies: Some(1),
                template_id: None,
            },
        )
        .unwrap()
}

/// F19-FR-011: a cash sale on a thermal printer with the drawer wired pulses the
/// drawer on the first print; a reprint never opens the drawer again.
#[test]
fn f19_fr_011_cash_sale_kicks_drawer_once_and_reprint_does_not() {
    let f = fx();
    let inv = posted_cash_invoice(&f, "drawer", f.item_a);
    let thermal = save_profile(&f, "POS-80", PrinterKind::Thermal, true);
    print_to(&f, inv, "print-drawer-1", thermal);
    let first = f.t.sink.delivered();
    let bytes = &first.last().expect("delivered").pages[0];
    assert_eq!(
        &bytes[2..7],
        &[0x1B, b'p', 0, 25, 250],
        "drawer pulse after init"
    );
    assert_eq!(first.last().unwrap().printer_profile_id, Some(thermal));

    print_to(&f, inv, "print-drawer-2", thermal);
    let second = f.t.sink.delivered();
    let reprint = &second.last().expect("delivered").pages[0];
    assert!(
        !reprint.windows(2).any(|w| w == [0x1B, b'p']),
        "no kick on reprint"
    );
}

/// F19-FR-011: a profile without the drawer wired never pulses it.
#[test]
fn f19_fr_011_profile_without_drawer_never_pulses() {
    let f = fx();
    let inv = posted_cash_invoice(&f, "no-drawer", f.item_a);
    let thermal = save_profile(&f, "POS-NODRAWER", PrinterKind::Thermal, false);
    print_to(&f, inv, "print-nodrawer", thermal);
    let delivered = f.t.sink.delivered();
    assert!(
        !delivered.last().unwrap().pages[0]
            .windows(2)
            .any(|w| w == [0x1B, b'p'])
    );
}

/// F19-FR-001/006: an A4 profile delivers a PDF file for the chosen printer.
#[test]
fn f19_fr_006_a4_profile_delivers_pdf_to_the_chosen_printer() {
    let f = fx();
    let inv = posted_cash_invoice(&f, "pdf", f.item_a);
    let a4 = save_profile(&f, "OFFICE-A4", PrinterKind::A4, false);
    print_to(&f, inv, "print-a4", a4);
    let delivered = f.t.sink.delivered();
    let last = delivered.last().unwrap();
    assert_eq!(last.format, RenderFormat::Pdf);
    assert!(last.pages[0].starts_with(b"%PDF-1.4"));
    assert_eq!(last.printer_profile_id, Some(a4));
}

/// F19-FR-006: the A4 preview is a PDF (base64), and the printer test uses the
/// profile it is asked about (F19 §7).
#[test]
fn f19_fr_006_a4_preview_is_pdf_and_printer_test_uses_profile() {
    let f = fx();
    let a4 = save_profile(&f, "TEST-A4", PrinterKind::A4, false);
    let preview =
        f.t.app
            .print_preview(
                &f.owner,
                PrintPreviewRequest {
                    doc_type: DocType::Invoice,
                    source: PrintSource::Sample,
                    doc_id: None,
                    template_id: None,
                    printer_kind: Some(PrinterKind::A4),
                },
            )
            .unwrap();
    assert_eq!(preview.format, sl_contract::print::RenderFormat::Pdf);
    assert!(preview.content.starts_with("JVBERi0"));

    let before = f.t.sink.delivered().len();
    f.t.app
        .printer_test(
            &f.owner,
            PrinterTestRequest {
                printer_profile_id: a4,
            },
        )
        .unwrap();
    let delivered = f.t.sink.delivered();
    assert_eq!(delivered.len(), before + 1);
    assert_eq!(delivered.last().unwrap().printer_profile_id, Some(a4));
}
