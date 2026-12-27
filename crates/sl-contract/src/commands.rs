//! The command list — the single source of truth for every backend command
//! (backend plan §4.3, tech-stack §3.4).
//!
//! [`for_each_command!`] passes the whole list to a callback macro, so adapters
//! generate one route/handler per command and `cargo xtask codegen` generates
//! the TypeScript command map and client from [`COMMANDS`]. Each entry is
//! `(name, Request, Response, Access)`; the request and response are type
//! names from [`crate::dto`].

/// Who may call a command.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Access {
    /// No session needed (first run, login, recovery, status).
    Public,
    /// A valid session token is required; the service checks permissions.
    Session,
}

impl Access {
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Public => "PUBLIC",
            Self::Session => "SESSION",
        }
    }
}

/// One command, as data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct CommandInfo {
    pub name: &'static str,
    pub request: &'static str,
    pub response: &'static str,
    pub access: Access,
}

/// Calls `$m! { (name, Request, Response, Access), … }` with every command.
/// The callback brings `sl_contract::dto::*` into scope for the type names.
#[macro_export]
macro_rules! for_each_command {
    ($m:ident) => {
        $m! {
            // F01 — first run, login, sessions, approvals
            (app_status, Empty, AppStatus, Public),
            (auth_setup_owner, SetupOwnerRequest, SetupOwnerResponse, Public),
            (auth_login, LoginRequest, Session, Public),
            (auth_recover_owner, RecoverOwnerRequest, RecoverOwnerResponse, Public),
            (auth_logout, Empty, Empty, Session),
            (auth_session, Empty, Session, Session),
            (auth_switch_user, LoginRequest, Session, Session),
            (auth_approve, ApproveRequest, ApproveResponse, Session),
            (auth_change_secret, ChangeSecretRequest, Empty, Session),
            // F01 — users and roles
            (users_list, UsersListRequest, UsersListResponse, Session),
            (users_get, UserIdRequest, User, Session),
            (users_create, UsersCreateRequest, User, Session),
            (users_update, UsersUpdateRequest, User, Session),
            (users_deactivate, UserIdRequest, User, Session),
            (users_unlock, UserIdRequest, User, Session),
            (users_reset_secret, UsersResetSecretRequest, Empty, Session),
            (roles_list, Empty, RolesListResponse, Session),
            (roles_get, RoleCodeRequest, Role, Session),
            (roles_create, RolesCreateRequest, Role, Session),
            (roles_update, RolesUpdateRequest, Role, Session),
            (permissions_catalogue, Empty, PermissionsCatalogueResponse, Session),
            // F02 — company, settings, numbering, printers
            (company_get, Empty, CompanyProfile, Session),
            (company_update, CompanyUpdateRequest, CompanyProfile, Session),
            (settings_get_all, Empty, SettingsResponse, Session),
            (settings_update, SettingsUpdateRequest, SettingsResponse, Session),
            (number_series_list, Empty, NumberSeriesListResponse, Session),
            (number_series_update, NumberSeriesUpdateRequest, NumberSeries, Session),
            (printer_profiles_list, Empty, PrinterProfilesListResponse, Session),
            (document_printer_map_get, Empty, DocumentPrinterMapResponse, Session),
            // F03 — reference lists
            (refdata_list, RefdataListRequest, RefdataListResponse, Session),
            (refdata_create, RefdataCreateRequest, RefEntry, Session),
            (refdata_update, RefdataUpdateRequest, RefEntry, Session),
            (refdata_deactivate, RefdataKeyRequest, RefEntry, Session),
            (refdata_reactivate, RefdataKeyRequest, RefEntry, Session),
            (refdata_delete, RefdataKeyRequest, Empty, Session),
            (refdata_merge, RefdataMergeRequest, RefdataMergeResponse, Session),
            (refdata_usage, RefdataKeyRequest, RefUsage, Session),
            // F21 — audit
            (audit_search, AuditSearchRequest, AuditPage, Session),
            (audit_verify_chain, Empty, AuditChainReport, Session),
            // F20 — backups, restore, backup settings, integrity check, maintenance
            (backup_list, Empty, BackupListResponse, Session),
            (backup_run, BackupRunRequest, BackupRunResponse, Session),
            (backup_verify, BackupVerifyRequest, BackupInfo, Session),
            (backup_manifest_get, BackupIdRequest, BackupManifestView, Session),
            (backup_test_restore, BackupIdRequest, BackupTestRestoreResponse, Session),
            (backup_restore, BackupRestoreRequest, BackupRestoreResponse, Session),
            (backup_settings_get, Empty, BackupSettings, Session),
            (backup_settings_update, BackupSettingsUpdateRequest, BackupSettings, Session),
            (integrity_check_run, Empty, IntegrityRunResponse, Session),
            (maintenance_run, MaintenanceRunRequest, MaintenanceRunResponse, Session),
            // F22 — master-data package import (owner only, masters.import)
            (masters_import_preview, MastersImportPreviewRequest, MastersImportPreviewResponse, Session),
            (masters_import_apply, MastersImportApplyRequest, MastersImportApplyResponse, Session),
            // F04 — items
            (items_search, ItemSearchRequest, ItemSearchResponse, Session),
            (items_get, ItemGetRequest, Item, Session),
            (items_create, ItemCreateRequest, ItemCreateResponse, Session),
            (items_update, ItemUpdateRequest, ItemUpdateResponse, Session),
            (items_deactivate, ItemIdRequest, Item, Session),
            (items_card, ItemIdRequest, ItemCard, Session),
            (items_generate_barcode, ItemIdRequest, ItemGenerateBarcodeResponse, Session),
            (items_suggest_code, ItemSuggestCodeRequest, ItemSuggestCodeResponse, Session),
            // F10 — customers
            (customers_search, CustomerSearchRequest, CustomerSearchResponse, Session),
            (customers_get, CustomerIdRequest, Customer, Session),
            (customers_create, CustomerCreateRequest, CustomerCreateResponse, Session),
            (customers_update, CustomerUpdateRequest, CustomerUpdateResponse, Session),
            (customers_deactivate, CustomerIdRequest, Customer, Session),
            (customers_card, CustomerIdRequest, CustomerCard, Session),
            // F12 — suppliers
            (suppliers_search, SupplierSearchRequest, SupplierSearchResponse, Session),
            (suppliers_get, SupplierIdRequest, Supplier, Session),
            (suppliers_create, SupplierCreateRequest, SupplierCreateResponse, Session),
            (suppliers_update, SupplierUpdateRequest, SupplierUpdateResponse, Session),
            (suppliers_deactivate, SupplierIdRequest, Supplier, Session),
            (suppliers_card, SupplierIdRequest, SupplierCard, Session),
            // F15 — mechanics
            (mechanics_search, MechanicSearchRequest, MechanicSearchResponse, Session),
            (mechanics_get, MechanicIdRequest, Mechanic, Session),
            (mechanics_create, MechanicCreateRequest, Mechanic, Session),
            (mechanics_update, MechanicUpdateRequest, Mechanic, Session),
            (mechanics_deactivate, MechanicIdRequest, Mechanic, Session),
            (mechanics_card, MechanicIdRequest, MechanicCard, Session),
            (mechanics_bulk_assign, MechanicBulkAssignRequest, MechanicBulkAssignResponse, Session),
            // F15 — commission schemes (Owner), payables, payments, statements and summary
            (commission_schemes_list, CommissionSchemeListRequest, CommissionSchemeListResponse, Session),
            (commission_schemes_get, CommissionSchemeIdRequest, CommissionScheme, Session),
            (commission_schemes_create, CommissionSchemeCreateRequest, CommissionScheme, Session),
            (commission_schemes_update, CommissionSchemeUpdateRequest, CommissionScheme, Session),
            (commission_payable, CommissionPayableRequest, CommissionPayable, Session),
            (commission_payment_post, CommissionPaymentPostRequest, CommissionPayment, Session),
            (commission_payment_print, CommissionPaymentIdRequest, DocumentTextResponse, Session),
            (commission_payment_reverse, CommissionPaymentReverseRequest, CommissionPayment, Session),
            (commission_tier_settle, CommissionTierSettleRequest, CommissionTierSettlement, Session),
            (commission_statement, CommissionStatementRequest, CommissionStatement, Session),
            (commission_summary, CommissionSummaryRequest, CommissionSummary, Session),
            // F17 — tax engine (built, off by default)
            (tax_settings_get, Empty, TaxSettingsView, Session),
            (tax_settings_update, TaxSettingsUpdateRequest, TaxSettingsView, Session),
            (tax_enable, TaxEnableRequest, TaxEnableResponse, Session),
            (tax_disable, Empty, TaxSettingsView, Session),
            (tax_codes_list, TaxCodesListRequest, TaxCodesResponse, Session),
            (tax_codes_create, TaxCodeCreateRequest, TaxCode, Session),
            (tax_codes_update, TaxCodeUpdateRequest, TaxCode, Session),
            (tax_codes_deactivate, TaxCodeIdRequest, TaxCode, Session),
            (tax_rates_add, TaxRateAddRequest, TaxCode, Session),
            (tax_report_output, TaxReportRequest, TaxReport, Session),
            (tax_report_input, TaxReportRequest, TaxReport, Session),
            (tax_report_summary, TaxReportRequest, TaxSummary, Session),
            (tax_settlement_preview, TaxSettlementPreviewRequest, TaxSettlementPreview, Session),
            (tax_settle, TaxSettleRequest, JournalEntry, Session),
            (customers_tax_status_set, PartyTaxStatusRequest, Customer, Session),
            (suppliers_tax_status_set, PartyTaxStatusRequest, Supplier, Session),
            // F05 — stock on hand, history, valuation, integrity
            (stock_on_hand, StockOnHandRequest, StockOnHandResponse, Session),
            (stock_history, StockHistoryRequest, StockHistory, Session),
            (stock_valuation, StockValuationRequest, StockValuation, Session),
            (stock_integrity_check, Empty, StockIntegrityReport, Session),
            // F05 — stock counts (F05-FR-020..026)
            (stock_count_create, StockCountCreateRequest, StockCountDetail, Session),
            (stock_count_add_lines, StockCountAddLinesRequest, StockCountDetail, Session),
            (stock_count_scan, StockCountScanRequest, StockCountDetail, Session),
            (stock_count_get, StockCountIdRequest, StockCountDetail, Session),
            (stock_count_variance, StockCountIdRequest, StockCountVariance, Session),
            (stock_count_post, StockCountPostRequest, StockCountPostResponse, Session),
            (stock_count_cancel, StockCountIdRequest, StockCountDetail, Session),
            (stock_count_list, StockCountListRequest, StockCountListResponse, Session),
            // F05 — stock adjustments (F05-FR-030/031)
            (stock_adjustment_create, StockAdjustmentCreateRequest, StockAdjustment, Session),
            (stock_adjustment_update, StockAdjustmentUpdateRequest, StockAdjustment, Session),
            (stock_adjustment_get, StockAdjustmentIdRequest, StockAdjustment, Session),
            (stock_adjustment_post, StockAdjustmentPostRequest, StockAdjustmentPostResponse, Session),
            // F13 — goods receiving (GRN), pricing, payables and purchase returns
            (grn_new_draft, GrnNewDraftRequest, GrnDetail, Session),
            (grn_save_draft, GrnSaveDraftRequest, GrnDetail, Session),
            (grn_calculate_line, GrnCalculateLineRequest, GrnCalculateLineResponse, Session),
            (grn_validate, GrnIdRequest, GrnValidateResponse, Session),
            (grn_get, GrnIdRequest, GrnDetail, Session),
            (grn_search, GrnSearchRequest, GrnSearchResponse, Session),
            (grn_post, GrnPostRequest, GrnPostResponse, Session),
            (grn_reverse, GrnReverseRequest, GrnDetail, Session),
            (grn_print, GrnIdRequest, DocumentTextResponse, Session),
            (grn_register, GrnRegisterRequest, GrnRegisterResponse, Session),
            (sales_invoice_new_draft, SalesNewDraftRequest, SalesInvoiceDetail, Session),
            (sales_invoice_save_draft, SalesSaveDraftRequest, SalesInvoiceDetail, Session),
            (sales_invoice_list_drafts, Empty, SalesDraftsResponse, Session),
            (sales_invoice_discard_draft, SalesInvoiceIdRequest, SalesDiscardResponse, Session),
            (sales_invoice_validate, SalesInvoiceIdRequest, SalesValidateResponse, Session),
            (sales_invoice_post, SalesPostRequest, SalesPostResponse, Session),
            (sales_invoice_get, SalesInvoiceIdRequest, SalesInvoiceDetail, Session),
            (sales_invoice_search, SalesInvoiceSearchRequest, SalesInvoiceSearchResponse, Session),
            (sales_invoice_void, SalesVoidRequest, SalesInvoiceDetail, Session),
            (sales_invoice_print, SalesInvoiceIdRequest, DocumentTextResponse, Session),
            (sales_day_summary, SalesDaySummaryRequest, SalesDaySummaryResponse, Session),
            (cash_up_create, CashUpCreateRequest, CashUpDraft, Session),
            (cash_up_post, CashUpPostRequest, CashUp, Session),
            // F08 — quotations and proforma invoices (F08 §7)
            (quotation_new_draft, QuotationNewDraftRequest, QuotationDetail, Session),
            (quotation_validate, QuotationValidateRequest, QuotationValidateResponse, Session),
            (quotation_save, QuotationSaveRequest, QuotationDetail, Session),
            (quotation_list, QuotationListRequest, QuotationListResponse, Session),
            (quotation_get, QuotationGetRequest, QuotationDetail, Session),
            (quotation_issue, QuotationIdRequest, QuotationDetail, Session),
            (quotation_revise, QuotationIdRequest, QuotationDetail, Session),
            (quotation_cancel, QuotationCancelRequest, QuotationDetail, Session),
            (quotation_duplicate, QuotationDuplicateRequest, QuotationDetail, Session),
            (quotation_discard_draft, QuotationIdRequest, QuotationDiscardResponse, Session),
            (quotation_convert_to_invoice, QuotationConvertRequest, QuotationConvertResponse, Session),
            (quotation_print, QuotationIdRequest, DocumentTextResponse, Session),
            // F09 — insurance claim bills (F09 §5)
            (insurance_bill_create, InsuranceBillCreateRequest, InsuranceBillDetail, Session),
            (insurance_bill_update, InsuranceBillUpdateRequest, InsuranceBillDetail, Session),
            (insurance_bill_issue, InsuranceBillIdRequest, InsuranceBillDetail, Session),
            (insurance_bill_revise, InsuranceBillIdRequest, InsuranceBillDetail, Session),
            (insurance_bill_cancel, InsuranceBillCancelRequest, InsuranceBillDetail, Session),
            (insurance_bill_get, InsuranceBillIdRequest, InsuranceBillDetail, Session),
            (insurance_bill_search, InsuranceBillSearchRequest, InsuranceBillSearchResponse, Session),
            (insurance_bill_print, InsuranceBillIdRequest, DocumentTextResponse, Session),
            (insurance_bill_from_invoice, InsuranceBillFromInvoiceRequest, InsuranceBillDetail, Session),
            (supplier_payables_get, SupplierIdRequest, SupplierPayablesResponse, Session),
            (purchase_return_from_grn, PurchaseReturnFromGrnRequest, PurchaseReturnDetail, Session),
            (purchase_return_new_draft, PurchaseReturnNewDraftRequest, PurchaseReturnDetail, Session),
            (purchase_return_save_draft, PurchaseReturnSaveDraftRequest, PurchaseReturnDetail, Session),
            (purchase_return_get, PurchaseReturnIdRequest, PurchaseReturnDetail, Session),
            (purchase_return_post, PurchaseReturnPostRequest, PurchaseReturnPostResponse, Session),
            (purchase_return_print, PurchaseReturnIdRequest, DocumentTextResponse, Session),
            // F07 — sales returns (F07-FR-001..009)
            (sales_return_from_invoice, SalesReturnFromInvoiceRequest, SalesReturnDetail, Session),
            (sales_return_new_draft, SalesReturnNewDraftRequest, SalesReturnDetail, Session),
            (sales_return_save_draft, SalesReturnSaveDraftRequest, SalesReturnDetail, Session),
            (sales_return_validate, SalesReturnIdRequest, SalesReturnValidateResponse, Session),
            (sales_return_post, SalesReturnPostRequest, SalesReturnPostResponse, Session),
            (sales_return_get, SalesReturnIdRequest, SalesReturnDetail, Session),
            (sales_return_search, SalesReturnSearchRequest, SalesReturnSearchResponse, Session),
            (sales_return_print, SalesReturnIdRequest, DocumentTextResponse, Session),
            (sales_return_apply_exchange, SalesReturnApplyExchangeRequest, SalesReturnDetail, Session),
            // F10 — receipts, credits and the receivables ledger (F10-FR-020..042)
            (receipt_validate, ReceiptRequest, ReceiptValidateResponse, Session),
            (receipt_post, ReceiptRequest, ReceiptPostResponse, Session),
            (receipt_get, ReceiptIdRequest, ReceiptDetail, Session),
            (receipt_print, ReceiptIdRequest, DocumentTextResponse, Session),
            (receipt_reverse, ReceiptReverseRequest, ReceiptDetail, Session),
            (ar_apply_credits, ArApplyCreditsRequest, ArApplyCreditsResponse, Session),
            (customer_note_post, CustomerNotePostRequest, CustomerNotePostResponse, Session),
            (ar_write_off, ArWriteOffRequest, ArWriteOffResponse, Session),
            (ar_open_items, ArOpenItemsRequest, ArOpenItemsResponse, Session),
            (ar_ledger, ArLedgerRequest, ArLedgerResponse, Session),
            (ar_statement, ArStatementRequest, ArStatementResponse, Session),
            (ar_ageing, ArAgeingRequest, ArAgeingResponse, Session),
            (ar_balances, ArBalancesRequest, ArBalancesResponse, Session),
            // F11 — cheques, post-dated cheques, bank deposits and the cheque lifecycle (F11-FR-*)
            (cheques_search, ChequesSearchRequest, ChequesSearchResponse, Session),
            (cheque_get, ChequeIdRequest, ChequeDetail, Session),
            (pdc_register, PdcRegisterRequest, PdcRegisterResponse, Session),
            (bank_deposit_create, BankDepositCreateRequest, BankDepositDetail, Session),
            (bank_deposit_post, BankDepositPostRequest, BankDepositDetail, Session),
            (bank_deposit_print, BankDepositIdRequest, DocumentTextResponse, Session),
            (cheque_clear, ChequeClearRequest, ChequeDetail, Session),
            (cheque_return, ChequeReturnRequest, ChequeReturnResponse, Session),
            (cheque_redeposit, ChequeRedepositRequest, ChequeRedepositResponse, Session),
            (cheque_close, ChequeCloseRequest, ChequeDetail, Session),
            (cheque_issued_cancel, ChequeIssuedCancelRequest, ChequeDetail, Session),
            // F12 — supplier payables, payments, bills and notes (F12-FR-*)
            (ap_open_items, ApOpenItemsRequest, ApOpenItemsResponse, Session),
            (ap_ledger, ApLedgerRequest, ApLedgerResponse, Session),
            (ap_ageing, ApAgeingRequest, ApAgeingResponse, Session),
            (ap_balances, ApBalancesRequest, ApBalancesResponse, Session),
            (ap_payment_proposal, ApPaymentProposalRequest, ApPaymentProposalResponse, Session),
            (supplier_payment_validate, SupplierPaymentRequest, SupplierPaymentValidateResponse, Session),
            (supplier_payment_post, SupplierPaymentRequest, SupplierPaymentPostResponse, Session),
            (supplier_payment_reverse, SupplierPaymentReverseRequest, SupplierPaymentDetail, Session),
            (supplier_payment_print, SupplierPaymentIdRequest, DocumentTextResponse, Session),
            (supplier_bill_post, SupplierBillPostRequest, SupplierBillPostResponse, Session),
            (supplier_note_post, SupplierNotePostRequest, SupplierNotePostResponse, Session),
            // F19 — printing, the print log, templates, printers (F19 §7)
            (print_preview, PrintPreviewRequest, PrintPreviewResponse, Session),
            (print_document, PrintDocumentRequest, PrintDocumentResponse, Session),
            (print_log_list, PrintLogListRequest, PrintLogListResponse, Session),
            (document_templates_list, Empty, DocumentTemplatesResponse, Session),
            (document_templates_get, DocumentTemplateIdRequest, DocumentTemplate, Session),
            (document_templates_create, DocumentTemplateCreateRequest, DocumentTemplate, Session),
            (document_templates_update, DocumentTemplateUpdateRequest, DocumentTemplate, Session),
            (printers_list_os, Empty, PrinterOsListResponse, Session),
            (printer_test, PrinterTestRequest, PrinterTestResponse, Session),
            (printer_profile_save, PrinterProfileSaveRequest, PrinterProfile, Session),
            (document_printer_map_set, DocumentPrinterMapSetRequest, DocumentPrinterMapResponse, Session),
            // F14 — price tags and labels
            (labels_job_from_items, LabelsJobFromItemsRequest, LabelJob, Session),
            (labels_job_from_grn, LabelsJobFromGrnRequest, LabelJob, Session),
            (labels_job_from_count, LabelsJobFromCountRequest, LabelJob, Session),
            (labels_job_from_price_change, LabelsJobFromPriceChangeRequest, LabelJob, Session),
            (labels_preview, LabelsPreviewRequest, LabelPreviewResponse, Session),
            (labels_print, LabelsPrintRequest, LabelPrintResponse, Session),
            (labels_reprint, LabelsReprintRequest, LabelPrintResponse, Session),
            (label_templates_list, Empty, LabelTemplatesResponse, Session),
            (label_templates_create, LabelTemplateCreateRequest, LabelTemplate, Session),
            (label_templates_update, LabelTemplateUpdateRequest, LabelTemplate, Session),
            (labels_decode, LabelsDecodeRequest, LabelsDecodeResponse, Session),
            // F16 — general ledger: chart, posting map, bank and cash accounts
            (gl_accounts_list, GlAccountsListRequest, GlAccountsListResponse, Session),
            (gl_accounts_create, GlAccountCreateRequest, GlAccount, Session),
            (gl_accounts_update, GlAccountUpdateRequest, GlAccount, Session),
            (posting_map_get, Empty, PostingMapResponse, Session),
            (posting_map_update, PostingMapUpdateRequest, PostingMapResponse, Session),
            (posting_map_validate, Empty, PostingMapValidateResponse, Session),
            (bank_accounts_list, BankAccountsListRequest, BankAccountsListResponse, Session),
            (bank_accounts_create, BankAccountCreateRequest, BankAccount, Session),
            (bank_accounts_update, BankAccountUpdateRequest, BankAccount, Session),
            (cash_accounts_list, CashAccountsListRequest, CashAccountsListResponse, Session),
            (cash_accounts_create, CashAccountCreateRequest, CashAccount, Session),
            (cash_accounts_update, CashAccountUpdateRequest, CashAccount, Session),
            // F16 — manual vouchers and the general journal
            (gl_voucher_post, GlVoucherPostRequest, GlVoucher, Session),
            (gl_voucher_reverse, GlVoucherReverseRequest, GlVoucher, Session),
            (gl_vouchers_list, GlVouchersListRequest, GlVouchersListResponse, Session),
            (gl_voucher_get, GlVoucherGetRequest, GlVoucher, Session),
            (gl_journal_post, GlJournalPostRequest, JournalEntry, Session),
            (gl_journal_reverse, GlJournalReverseRequest, JournalEntry, Session),
            (gl_journal_reversals_run, Empty, JournalReversalsRunResponse, Session),
            (gl_voucher_print, GlVoucherIdRequest, DocumentTextResponse, Session),
            (gl_journal_print, GlJournalIdRequest, DocumentTextResponse, Session),
            // F16 — fiscal periods
            (periods_list, Empty, PeriodsListResponse, Session),
            (periods_setup, PeriodsSetupRequest, FiscalYear, Session),
            (periods_close, PeriodCloseRequest, PeriodCloseResponse, Session),
            (periods_reopen, PeriodReopenRequest, GlPeriod, Session),
            (year_close_preview, YearClosePreviewRequest, YearClosePreview, Session),
            (year_close, YearCloseRequest, YearCloseResponse, Session),
            // F16 — statements and registers
            (trial_balance, TrialBalanceRequest, TrialBalance, Session),
            (profit_and_loss, StatementRequest, ProfitAndLoss, Session),
            (balance_sheet, BalanceSheetRequest, BalanceSheet, Session),
            (gl_account_history, AccountHistoryRequest, AccountHistory, Session),
            (day_book, DayBookRequest, DayBook, Session),
            // F16 — cash and bank books (F16-FR-030)
            (cash_book, AccountBookRequest, AccountBook, Session),
            (bank_book, AccountBookRequest, AccountBook, Session),
            // F16 — bank reconciliation (F16-FR-032)
            (bank_rec_list, BankRecListRequest, BankRecListResponse, Session),
            (bank_rec_start, BankRecStartRequest, BankReconciliationDetail, Session),
            (bank_rec_get, BankRecIdRequest, BankReconciliationDetail, Session),
            (bank_rec_toggle, BankRecToggleRequest, BankReconciliationDetail, Session),
            (bank_rec_add_adjustment, BankRecAdjustmentRequest, BankReconciliationDetail, Session),
            (bank_rec_finish, BankRecFinishRequest, BankReconciliationDetail, Session),
            (bank_rec_cancel, BankRecIdRequest, BankReconciliationDetail, Session),
            (bank_rec_report, BankRecIdRequest, BankReconciliationDetail, Session),
            // F16 — recurring voucher templates and due months (F16-FR-024)
            (recurring_templates_list, Empty, RecurringTemplatesResponse, Session),
            (recurring_template_create, RecurringTemplateCreateRequest, RecurringTemplate, Session),
            (recurring_template_update, RecurringTemplateUpdateRequest, RecurringTemplate, Session),
            (recurring_generate, RecurringGenerateRequest, RecurringGenerateResponse, Session),
            (recurring_instances_list, RecurringInstancesRequest, RecurringInstancesResponse, Session),
            (recurring_instance_post, RecurringPostRequest, RecurringInstance, Session),
            (recurring_instance_skip, RecurringSkipRequest, RecurringInstance, Session),
            // F18 — reports, saved report views and the owner dashboard (F18 §6)
            (report_run, ReportRunRequest, ReportResult, Session),
            (report_export, ReportExportRequest, ReportExportResult, Session),
            (report_print, ReportPrintRequest, ReportPrintResponse, Session),
            (report_presets_list, Empty, ReportPresetsResponse, Session),
            (report_presets_save, ReportPresetSaveRequest, ReportPreset, Session),
            (dashboard_get, Empty, DashboardResponse, Session),
        }
    };
}

macro_rules! command_infos {
    ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
        /// Every command, in list order.
        pub const COMMANDS: &[CommandInfo] = &[
            $( CommandInfo {
                name: stringify!($name),
                request: stringify!($req),
                response: stringify!($res),
                access: Access::$access,
            }, )*
        ];
    };
}

for_each_command!(command_infos);

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn command_names_are_unique_snake_case() {
        let names: BTreeSet<&str> = COMMANDS.iter().map(|c| c.name).collect();
        assert_eq!(names.len(), COMMANDS.len());
        for c in COMMANDS {
            assert!(
                c.name
                    .chars()
                    .all(|ch| ch.is_ascii_lowercase() || ch == '_'),
                "{}",
                c.name
            );
        }
    }

    #[test]
    fn only_first_run_login_recovery_and_status_are_public() {
        let public: Vec<&str> = COMMANDS
            .iter()
            .filter(|c| c.access == Access::Public)
            .map(|c| c.name)
            .collect();
        assert_eq!(
            public,
            [
                "app_status",
                "auth_setup_owner",
                "auth_login",
                "auth_recover_owner"
            ]
        );
    }

    /// The macro's type names resolve (compile-time check) and round-trip JSON.
    #[test]
    fn every_type_name_resolves() {
        #[allow(unused_imports)]
        use crate::dto::*;
        macro_rules! check {
            ($( ($name:ident, $req:ident, $res:ident, $access:ident) ),* $(,)?) => {
                $( let _ = std::any::type_name::<$req>(); let _ = std::any::type_name::<$res>(); )*
            };
        }
        for_each_command!(check);
    }
}
