import { DIRECT_COMMANDS, type DirectCommandMap } from './direct';
import type { PrintLogRow, TemplateSaveRequest } from './p1';
import type { MastersImportApplyRequest } from '../generated/MastersImportApplyRequest';
import type { MastersImportApplyResponse } from '../generated/MastersImportApplyResponse';
import type { MastersImportPreviewRequest } from '../generated/MastersImportPreviewRequest';
import type { MastersImportPreviewResponse } from '../generated/MastersImportPreviewResponse';
import type { GlJournalIdRequest } from '../generated/GlJournalIdRequest';
import type { PartyTaxStatusRequest } from '../generated/PartyTaxStatusRequest';
import type { GlVoucherIdRequest } from '../generated/GlVoucherIdRequest';
import type {
  DayBook,
  DayBookRequest,
  GlJournalPostRequest,
  GlJournalReverseRequest,
  GlVoucher,
  GlVoucherGetRequest,
  GlVoucherPostRequest,
  GlVoucherReverseRequest,
  GlVouchersListRequest,
  GlVouchersListResponse,
  JournalEntry,
  JournalReversalsRunResponse,
} from './vouchers';
import type {
  TaxCode,
  TaxCodeCreateRequest,
  TaxCodeIdRequest,
  TaxCodeUpdateRequest,
  TaxCodesListRequest,
  TaxCodesResponse,
  TaxEnableRequest,
  TaxEnableResponse,
  TaxRateAddRequest,
  TaxReport,
  TaxReportRequest,
  TaxSettingsUpdateRequest,
  TaxSettingsView,
  TaxSettlementPreview,
  TaxSettlementPreviewRequest,
  TaxSettleRequest,
  TaxSummary,
} from './tax';

/** The print log filter: a document type or one document, newest first (F19-FR-009). */
export interface PrintLogListFilter {
  doc_type?: string;
  doc_id?: number;
  limit?: number;
}
import type {
  BackupIdRequest,
  BackupListView,
  BackupManifestView,
  BackupRestoreRequest,
  BackupRestoreResponse,
  BackupSettings,
  BackupSettingsUpdateRequest,
  BackupTestRestoreResponse,
  IntegrityRunResponse,
  MaintenanceRunResponse,
} from './backup';
import type {
  AppStatus,
  ApproveRequest,
  ApproveResponse,
  BackupInfo,
  DemoUser,
  LoginRequest,
  PermissionDef,
  Role,
  RolesUpdateRequest,
  Session,
  SetupOwnerRequest,
  SetupOwnerResponse,
  User,
  UsersCreateRequest,
  UsersDeactivateRequest,
  UsersResetSecretRequest,
  UsersUpdateRequest,
} from './auth';
import type { DashboardData } from './dashboard';
import type {
  Customer,
  CustomersCreateRequest,
  CustomersSearchRequest,
  CustomersUpdateRequest,
  Item,
  ItemSearchHit,
  ItemsSearchRequest,
  Mechanic,
  MechanicCreateInput,
  RefData,
  RefEntryKey,
  RefFields,
  RefListEntry,
  RefListKind,
  RefMergeResult,
  RefUsage,
  Supplier,
  SuppliersSearchRequest,
} from './master';
import type {
  InvoiceDraft,
  InvoiceGetRequest,
  InvoiceNewDraftRequest,
  InvoicePostRequest,
  InvoiceSaveDraftRequest,
  InvoiceSearchRequest,
  InvoiceValidateRequest,
  InvoiceValidateResult,
  InvoiceVoidRequest,
  PrintPreviewRequest,
  PrintPreviewResult,
  SalesInvoice,
  SalesInvoicePrintRequest,
  SavedDraft,
} from './documents';
import type {
  ArAgeingRequest,
  ArAgeingResult,
  ArEntry,
  ArLedgerRequest,
  ArOpenItem,
  ArOpenItemsRequest,
  CashUp,
  CashUpCreateRequest,
  CashUpDraft,
  CashUpPostRequest,
  ArWriteOffRequest,
  ArWriteOffResult,
  CustomerCard,
  CustomerNotePostRequest,
  CustomerNotePostResult,
  DaySummary,
  DaySummaryRequest,
  ReceiptPostRequest,
  ReceiptPostResult,
  ReceiptValidateRequest,
  ReceiptValidateResult,
} from './receivables';
import type {
  CompanyProfile,
  NumberSeries,
  NumberSeriesUpdateRequest,
  PrinterProfile,
  SettingDef,
  SettingsUpdateRequest,
} from './settings';
import type {
  ReportExportRequest,
  ReportExportResult,
  ReportPreset,
  ReportPresetSaveRequest,
  ReportPrintRequest,
  ReportResult,
  ReportRunRequest,
} from './reports';
import type {
  StockAdjustment,
  StockAdjustmentCreateRequest,
  StockAdjustmentIdRequest,
  StockAdjustmentPostRequest,
  StockAdjustmentPostResult,
  StockAdjustmentUpdateRequest,
  StockCount,
  StockCountAddLinesRequest,
  StockCountIdRequest,
  StockCountCreateRequest,
  StockCountPostRequest,
  StockCountPostResult,
  StockCountScanRequest,
  StockCountVariance,
  ItemCard,
  ItemSuggestCodeRequest,
  ItemSuggestCodeResult,
  ItemsCreateRequest,
  ItemsUpdateRequest,
  StockHistoryRequest,
  StockHistoryResult,
  StockOnHandRequest,
  StockOnHandRow,
  StockValuationRequest,
  StockValuationResult,
} from './inventory';
import type {
  Grn,
  GrnCalculateLineRequest,
  GrnCalculateLineResult,
  GrnDraft,
  GrnGetRequest,
  GrnListRow,
  GrnNewDraftRequest,
  GrnPostRequest,
  GrnPrintRequest,
  GrnSaveDraftRequest,
  GrnSearchRequest,
  GrnValidateRequest,
  GrnValidateResult,
  SavedGrnDraft,
} from './purchasing';
import type {
  ApEntry,
  ApLedgerRequest,
  SupplierCard,
  SupplierNotePostRequest,
  SupplierNotePostResult,
} from './payables';
import type {
  InsuranceBill,
  InsuranceBillCancelRequest,
  InsuranceBillCreateRequest,
  InsuranceBillFromInvoiceRequest,
  InsuranceBillIdRequest,
  InsuranceBillSearchRequest,
  InsuranceBillSummary,
  InsuranceBillUpdateRequest,
  InsurancePrintResult,
} from './insurance';
import type {
  AuditPage,
  AuditSearchRequest,
  BackupRunResult,
  BankAccount,
  BankAccountsListRequest,
  Cheque,
  ChequeActionRequest,
  ChequesSearchRequest,
  DocumentTemplate,
  LabelCountOption,
  LabelDecodeResult,
  LabelSheetPreview,
  LabelTemplate,
  LabelTemplateSaveRequest,
  LabelsPrintResult,
  LabelsSheetPrintRequest,
  LabelsSheetRequest,
  CommissionPayRequest,
  CommissionPaymentReverseRequest,
  CommissionPaymentView,
  CommissionTierSettleRequest,
  CommissionTierSettlementView,
  MechanicCard,
  MechanicSummary,
  PrinterSetup,
  Quotation,
  QuotationConvertRequest,
  QuotationConvertResult,
  QuotationDraft,
  QuotationGetRequest,
  QuotationListRequest,
  QuotationSaveRequest,
  QuotationValidateRequest,
  QuotationValidateResult,
  SalesReturn,
  SalesReturnDraft,
  SalesReturnFromInvoiceRequest,
  SalesReturnListRequest,
  SalesReturnPostRequest,
  SalesReturnValidateRequest,
  SalesReturnValidateResult,
} from './p1';
import type {
  AccountBook,
  AccountBookRequest,
  BankRef,
  BankAccountCreateRequest,
  BankAccountUpdateRequest,
  BankRecAdjustmentRequest,
  BankRecFinishRequest,
  BankRecIdRequest,
  BankRecListRequest,
  BankRecListResponse,
  BankRecStartRequest,
  BankRecToggleRequest,
  BankReconciliationDetail,
  CashAccount,
  CashAccountCreateRequest,
  CashAccountUpdateRequest,
  CashAccountsListRequest,
  FiscalYear,
  GlPeriod,
  PeriodCloseRequest,
  PeriodCloseResponse,
  PeriodReopenRequest,
  PeriodsListResponse,
  PeriodsSetupRequest,
  YearClosePreview,
  YearClosePreviewRequest,
  YearCloseRequest,
  YearCloseResponse,
  GlAccountsListRequest,
  GlAccountsListResponse,
} from './ledger';
import type {
  RecurringGenerateRequest,
  RecurringGenerateResponse,
  RecurringInstance,
  RecurringInstancesRequest,
  RecurringInstancesResponse,
  RecurringPostRequest,
  RecurringSkipRequest,
  RecurringTemplate,
  RecurringTemplateCreateRequest,
  RecurringTemplatesResponse,
  RecurringTemplateUpdateRequest,
} from './recurring';

/** Every command the prototype knows (plan §7). Names follow `<area>_<entity>_<action>`. */
export const COMMAND_NAMES = [
  ...DIRECT_COMMANDS,
  // F01
  'app_status',
  'auth_setup_owner',
  'auth_login',
  'auth_logout',
  'auth_session',
  'auth_approve',
  'users_list',
  'users_get',
  'users_create',
  'users_update',
  'users_deactivate',
  'users_reset_secret',
  'roles_list',
  'roles_get',
  'roles_update',
  'permissions_catalogue',
  // F02
  'company_get',
  'company_update',
  'settings_get_all',
  'settings_update',
  'number_series_list',
  'number_series_update',
  'printer_profiles_list',
  // F03
  'refdata_list',
  'refdata_entries',
  'refdata_create',
  'refdata_update',
  'refdata_deactivate',
  'refdata_reactivate',
  'refdata_delete',
  'refdata_merge',
  'refdata_usage',
  // F04
  'items_search',
  'items_get',
  'items_card',
  'items_create',
  'items_update',
  'items_suggest_code',
  // F05
  'stock_on_hand',
  'stock_history',
  'stock_valuation',
  // F05 stock counts (opening count included) and adjustments
  'stock_count_create',
  'stock_count_add_lines',
  'stock_count_scan',
  'stock_count_get',
  'stock_count_variance',
  'stock_count_post',
  'stock_count_cancel',
  'stock_adjustment_create',
  'stock_adjustment_update',
  'stock_adjustment_get',
  'stock_adjustment_post',
  // F06
  'sales_invoice_new_draft',
  'sales_invoice_save_draft',
  'sales_invoice_list_drafts',
  'sales_invoice_validate',
  'sales_invoice_post',
  'sales_invoice_get',
  'sales_invoice_search',
  'sales_invoice_void',
  'sales_invoice_print',
  'sales_day_summary',
  'cash_up_create',
  'cash_up_post',
  // F10 / F12
  'customers_search',
  'customers_get',
  'customers_create',
  'customers_update',
  'customers_card',
  'mechanics_list',
  'mechanics_create',
  'ar_ledger',
  'ar_open_items',
  'ar_ageing',
  'receipt_validate',
  'receipt_post',
  'customer_note_post',
  'ar_write_off',
  'supplier_note_post',
  'suppliers_search',
  'suppliers_get',
  'suppliers_card',
  'suppliers_tax_status_set',
  'ap_ledger',
  // F13
  'grn_new_draft',
  'grn_save_draft',
  'grn_calculate_line',
  'grn_validate',
  'grn_post',
  'grn_get',
  'grn_search',
  'grn_print',
  // F08 quotations
  'quotation_new_draft',
  'quotation_validate',
  'quotation_save',
  'quotation_list',
  'quotation_get',
  'quotation_convert_to_invoice',
  // F07 sales returns
  'sales_return_from_invoice',
  'sales_return_validate',
  'sales_return_post',
  'sales_return_list',
  // F11 cheques and bank accounts
  'cheques_search',
  'cheque_action',
  'bank_accounts_list',
  // The chart of accounts: the GL account a note line posts to (F10-FR-030, F12-FR-031).
  'gl_accounts_list',
  // F19 vouchers and journal entries as printed text (F16-FR-020, F19)
  'gl_voucher_print',
  'gl_journal_print',
  // F16 — bank and cash accounts, the books and the bank reconciliation (F16-FR-003, FR-030, FR-032)
  'bank_refs_list',
  'bank_accounts_create',
  'bank_accounts_update',
  'cash_accounts_list',
  'cash_accounts_create',
  'cash_accounts_update',
  'cash_book',
  'bank_book',
  'bank_rec_list',
  'bank_rec_start',
  'bank_rec_get',
  'bank_rec_toggle',
  'bank_rec_add_adjustment',
  'bank_rec_finish',
  'bank_rec_cancel',
  'bank_rec_report',
  'recurring_templates_list',
  'recurring_template_create',
  'recurring_template_update',
  'recurring_generate',
  'recurring_instances_list',
  'recurring_instance_post',
  'recurring_instance_skip',
  // F16 — manual vouchers (PV, RV, transfers) and the general journal (F16-FR-020..023)
  'gl_voucher_post',
  'gl_voucher_reverse',
  'gl_voucher_get',
  'gl_vouchers_list',
  'gl_journal_post',
  'gl_journal_reverse',
  'gl_journal_reversals_run',
  'day_book',
  // F17 — tax settings, codes and rates, tax reports and the settlement voucher (F17 §7, §8)
  'tax_settings_get',
  'tax_settings_update',
  'tax_enable',
  'tax_disable',
  'tax_codes_list',
  'tax_codes_create',
  'tax_codes_update',
  'tax_codes_deactivate',
  'tax_rates_add',
  'tax_report_output',
  'tax_report_input',
  'tax_report_summary',
  'tax_settlement_preview',
  'tax_settle',
  // F16 — fiscal periods and year-end close (F16-FR-040..042)
  'periods_list',
  'periods_setup',
  'periods_close',
  'periods_reopen',
  'year_close_preview',
  'year_close',
  // F09 insurance claim bills
  'insurance_bill_create',
  'insurance_bill_update',
  'insurance_bill_issue',
  'insurance_bill_revise',
  'insurance_bill_cancel',
  'insurance_bill_get',
  'insurance_bill_search',
  'insurance_bill_print',
  'insurance_bill_from_invoice',
  // F15 mechanics and commission
  'mechanics_overview',
  'mechanics_card',
  'mechanics_tier_settle',
  'mechanics_pay',
  'mechanics_payment_reverse',
  // F21 audit log
  'audit_search',
  // F22 master-data package import (owner only)
  'masters_import_preview',
  'masters_import_apply',
  // F20 backups, restore, settings, integrity and maintenance
  'backup_manifest_get',
  'backup_test_restore',
  'backup_restore',
  'backup_settings_get',
  'backup_settings_update',
  'integrity_check_run',
  'maintenance_run',
  'backup_run',
  'backup_verify',
  // F14 labels
  'label_templates_list',
  'label_template_save',
  'labels_sheet_preview',
  'labels_sheet_print',
  'labels_decode',
  'label_counts_posted',
  // F19 printers and templates
  'printers_setup',
  'templates_list',
  'template_save',
  'print_log_list',
  // F18 / F19 / F20
  'dashboard_get',
  'report_run',
  'report_export',
  'report_print',
  'report_presets_list',
  'report_presets_save',
  'print_preview',
  'backup_list',
  // Prototype only (not in the spec): login screen demo list and session restore after a reload.
  'proto_demo_users',
  'proto_session_get',
] as const;

export type CommandName = (typeof COMMAND_NAMES)[number];

/** Request/response shapes for the commands implemented in the current slice. */
export interface CommandMap extends DirectCommandMap {
  /** Public: first-run check. True while the database has no Owner (F01-AC-001). */
  app_status: { req: Record<string, never>; res: AppStatus };
  /** Public, first run only: creates the Owner, opens its session and returns the one-time recovery code (F01-FR-001). */
  auth_setup_owner: { req: SetupOwnerRequest; res: SetupOwnerResponse };
  auth_login: { req: LoginRequest; res: Session };
  auth_logout: { req: Record<string, never>; res: null };
  /** The current session (Tauri and HTTP; the mock answers with `proto_session_get`). */
  auth_session: { req: Record<string, never>; res: Session };
  auth_approve: { req: ApproveRequest; res: ApproveResponse };
  users_list: { req: Record<string, never>; res: User[] };
  users_create: { req: UsersCreateRequest; res: User };
  users_update: { req: UsersUpdateRequest; res: User };
  users_deactivate: { req: UsersDeactivateRequest; res: User };
  users_reset_secret: { req: UsersResetSecretRequest; res: null };
  roles_list: { req: Record<string, never>; res: Role[] };
  roles_update: { req: RolesUpdateRequest; res: Role };
  permissions_catalogue: { req: Record<string, never>; res: PermissionDef[] };
  company_get: { req: Record<string, never>; res: CompanyProfile };
  company_update: { req: CompanyProfile; res: CompanyProfile };
  settings_get_all: { req: Record<string, never>; res: SettingDef[] };
  settings_update: { req: SettingsUpdateRequest; res: SettingDef[] };
  number_series_list: { req: Record<string, never>; res: NumberSeries[] };
  number_series_update: { req: NumberSeriesUpdateRequest; res: NumberSeries };
  printer_profiles_list: { req: Record<string, never>; res: PrinterProfile[] };
  refdata_list: { req: Record<string, never>; res: RefData };
  refdata_entries: { req: { kind: RefListKind }; res: RefListEntry[] };
  refdata_create: {
    req: { client_request_id: string; kind: RefListKind; fields: RefFields };
    res: RefListEntry;
  };
  refdata_update: {
    req: RefEntryKey & { fields: RefFields; row_version?: number };
    res: RefListEntry;
  };
  refdata_deactivate: { req: RefEntryKey; res: RefListEntry };
  refdata_reactivate: { req: RefEntryKey; res: RefListEntry };
  refdata_delete: { req: RefEntryKey; res: null };
  refdata_merge: {
    req: {
      kind: RefListKind;
      source_id: number;
      target_id: number;
      /** Units only. */
      source_code?: string;
      target_code?: string;
    };
    res: RefMergeResult;
  };
  refdata_usage: { req: RefEntryKey; res: RefUsage };
  items_search: { req: ItemsSearchRequest; res: ItemSearchHit[] };
  items_get: { req: { id: number }; res: Item };
  items_card: { req: { id: number }; res: ItemCard };
  items_create: { req: ItemsCreateRequest; res: Item };
  items_update: { req: ItemsUpdateRequest; res: Item };
  items_suggest_code: { req: ItemSuggestCodeRequest; res: ItemSuggestCodeResult };
  stock_on_hand: { req: StockOnHandRequest; res: StockOnHandRow[] };
  stock_history: { req: StockHistoryRequest; res: StockHistoryResult };
  stock_valuation: { req: StockValuationRequest; res: StockValuationResult };
  stock_count_create: { req: StockCountCreateRequest; res: StockCount };
  stock_count_add_lines: { req: StockCountAddLinesRequest; res: StockCount };
  stock_count_scan: { req: StockCountScanRequest; res: StockCount };
  stock_count_get: { req: StockCountIdRequest; res: StockCount };
  stock_count_variance: { req: StockCountIdRequest; res: StockCountVariance };
  stock_count_post: { req: StockCountPostRequest; res: StockCountPostResult };
  stock_count_cancel: { req: StockCountIdRequest; res: StockCount };
  stock_adjustment_create: { req: StockAdjustmentCreateRequest; res: StockAdjustment };
  stock_adjustment_update: { req: StockAdjustmentUpdateRequest; res: StockAdjustment };
  stock_adjustment_get: { req: StockAdjustmentIdRequest; res: StockAdjustment };
  stock_adjustment_post: { req: StockAdjustmentPostRequest; res: StockAdjustmentPostResult };
  customers_search: { req: CustomersSearchRequest; res: Customer[] };
  customers_get: { req: { id: number }; res: Customer };
  customers_create: { req: CustomersCreateRequest; res: Customer };
  customers_update: { req: CustomersUpdateRequest; res: Customer };
  mechanics_list: { req: Record<string, never>; res: Mechanic[] };
  mechanics_create: { req: MechanicCreateInput; res: Mechanic };
  suppliers_search: { req: SuppliersSearchRequest; res: Supplier[] };
  suppliers_get: { req: { id: number }; res: Supplier };
  suppliers_card: { req: { id: number }; res: SupplierCard };
  suppliers_tax_status_set: { req: PartyTaxStatusRequest; res: Supplier };
  ap_ledger: { req: ApLedgerRequest; res: ApEntry[] };
  grn_new_draft: { req: GrnNewDraftRequest; res: GrnDraft };
  grn_save_draft: { req: GrnSaveDraftRequest; res: SavedGrnDraft };
  grn_calculate_line: { req: GrnCalculateLineRequest; res: GrnCalculateLineResult };
  grn_validate: { req: GrnValidateRequest; res: GrnValidateResult };
  grn_post: { req: GrnPostRequest; res: Grn };
  grn_get: { req: GrnGetRequest; res: Grn };
  grn_search: { req: GrnSearchRequest; res: GrnListRow[] };
  grn_print: { req: GrnPrintRequest; res: PrintPreviewResult };
  quotation_new_draft: { req: Record<string, never>; res: QuotationDraft };
  quotation_validate: { req: QuotationValidateRequest; res: QuotationValidateResult };
  quotation_save: { req: QuotationSaveRequest; res: Quotation };
  quotation_list: { req: QuotationListRequest; res: Quotation[] };
  quotation_get: { req: QuotationGetRequest; res: Quotation };
  quotation_convert_to_invoice: { req: QuotationConvertRequest; res: QuotationConvertResult };
  sales_return_from_invoice: { req: SalesReturnFromInvoiceRequest; res: SalesReturnDraft };
  sales_return_validate: { req: SalesReturnValidateRequest; res: SalesReturnValidateResult };
  sales_return_post: { req: SalesReturnPostRequest; res: SalesReturn };
  sales_return_list: { req: SalesReturnListRequest; res: SalesReturn[] };
  cheques_search: { req: ChequesSearchRequest; res: Cheque[] };
  cheque_action: { req: ChequeActionRequest; res: Cheque };
  bank_accounts_list: { req: BankAccountsListRequest; res: BankAccount[] };
  gl_accounts_list: { req: GlAccountsListRequest; res: GlAccountsListResponse };
  gl_voucher_print: { req: GlVoucherIdRequest; res: PrintPreviewResult };
  gl_journal_print: { req: GlJournalIdRequest; res: PrintPreviewResult };
  bank_refs_list: { req: Record<string, never>; res: BankRef[] };
  bank_accounts_create: { req: BankAccountCreateRequest; res: BankAccount };
  bank_accounts_update: { req: BankAccountUpdateRequest; res: BankAccount };
  cash_accounts_list: { req: CashAccountsListRequest; res: CashAccount[] };
  cash_accounts_create: { req: CashAccountCreateRequest; res: CashAccount };
  cash_accounts_update: { req: CashAccountUpdateRequest; res: CashAccount };
  cash_book: { req: AccountBookRequest; res: AccountBook };
  bank_book: { req: AccountBookRequest; res: AccountBook };
  bank_rec_list: { req: BankRecListRequest; res: BankRecListResponse };
  bank_rec_start: { req: BankRecStartRequest; res: BankReconciliationDetail };
  bank_rec_get: { req: BankRecIdRequest; res: BankReconciliationDetail };
  bank_rec_toggle: { req: BankRecToggleRequest; res: BankReconciliationDetail };
  bank_rec_add_adjustment: { req: BankRecAdjustmentRequest; res: BankReconciliationDetail };
  bank_rec_finish: { req: BankRecFinishRequest; res: BankReconciliationDetail };
  bank_rec_cancel: { req: BankRecIdRequest; res: BankReconciliationDetail };
  bank_rec_report: { req: BankRecIdRequest; res: BankReconciliationDetail };
  recurring_templates_list: { req: Record<string, never>; res: RecurringTemplatesResponse };
  recurring_template_create: { req: RecurringTemplateCreateRequest; res: RecurringTemplate };
  recurring_template_update: { req: RecurringTemplateUpdateRequest; res: RecurringTemplate };
  recurring_generate: { req: RecurringGenerateRequest; res: RecurringGenerateResponse };
  recurring_instances_list: { req: RecurringInstancesRequest; res: RecurringInstancesResponse };
  recurring_instance_post: { req: RecurringPostRequest; res: RecurringInstance };
  recurring_instance_skip: { req: RecurringSkipRequest; res: RecurringInstance };
  gl_voucher_post: { req: GlVoucherPostRequest; res: GlVoucher };
  gl_voucher_reverse: { req: GlVoucherReverseRequest; res: GlVoucher };
  gl_voucher_get: { req: GlVoucherGetRequest; res: GlVoucher };
  gl_vouchers_list: { req: GlVouchersListRequest; res: GlVouchersListResponse };
  gl_journal_post: { req: GlJournalPostRequest; res: JournalEntry };
  gl_journal_reverse: { req: GlJournalReverseRequest; res: JournalEntry };
  gl_journal_reversals_run: { req: Record<string, never>; res: JournalReversalsRunResponse };
  day_book: { req: DayBookRequest; res: DayBook };
  tax_settings_get: { req: Record<string, never>; res: TaxSettingsView };
  tax_settings_update: { req: TaxSettingsUpdateRequest; res: TaxSettingsView };
  tax_enable: { req: TaxEnableRequest; res: TaxEnableResponse };
  tax_disable: { req: Record<string, never>; res: TaxSettingsView };
  tax_codes_list: { req: TaxCodesListRequest; res: TaxCodesResponse };
  tax_codes_create: { req: TaxCodeCreateRequest; res: TaxCode };
  tax_codes_update: { req: TaxCodeUpdateRequest; res: TaxCode };
  tax_codes_deactivate: { req: TaxCodeIdRequest; res: TaxCode };
  tax_rates_add: { req: TaxRateAddRequest; res: TaxCode };
  tax_report_output: { req: TaxReportRequest; res: TaxReport };
  tax_report_input: { req: TaxReportRequest; res: TaxReport };
  tax_report_summary: { req: TaxReportRequest; res: TaxSummary };
  tax_settlement_preview: { req: TaxSettlementPreviewRequest; res: TaxSettlementPreview };
  tax_settle: { req: TaxSettleRequest; res: JournalEntry };
  periods_list: { req: Record<string, never>; res: PeriodsListResponse };
  periods_setup: { req: PeriodsSetupRequest; res: FiscalYear };
  periods_close: { req: PeriodCloseRequest; res: PeriodCloseResponse };
  periods_reopen: { req: PeriodReopenRequest; res: GlPeriod };
  year_close_preview: { req: YearClosePreviewRequest; res: YearClosePreview };
  year_close: { req: YearCloseRequest; res: YearCloseResponse };
  insurance_bill_create: { req: InsuranceBillCreateRequest; res: InsuranceBill };
  insurance_bill_update: { req: InsuranceBillUpdateRequest; res: InsuranceBill };
  insurance_bill_issue: { req: InsuranceBillIdRequest; res: InsuranceBill };
  insurance_bill_revise: { req: InsuranceBillIdRequest; res: InsuranceBill };
  insurance_bill_cancel: { req: InsuranceBillCancelRequest; res: InsuranceBill };
  insurance_bill_get: { req: InsuranceBillIdRequest; res: InsuranceBill };
  insurance_bill_search: { req: InsuranceBillSearchRequest; res: InsuranceBillSummary[] };
  insurance_bill_print: { req: InsuranceBillIdRequest; res: InsurancePrintResult };
  insurance_bill_from_invoice: { req: InsuranceBillFromInvoiceRequest; res: InsuranceBill };
  mechanics_overview: { req: Record<string, never>; res: MechanicSummary[] };
  mechanics_card: { req: { id: number }; res: MechanicCard };
  mechanics_tier_settle: { req: CommissionTierSettleRequest; res: CommissionTierSettlementView };
  mechanics_pay: { req: CommissionPayRequest; res: CommissionPaymentView };
  mechanics_payment_reverse: { req: CommissionPaymentReverseRequest; res: CommissionPaymentView };
  audit_search: { req: AuditSearchRequest; res: AuditPage };
  backup_run: { req: Record<string, never>; res: BackupRunResult };
  backup_verify: { req: { id: number }; res: BackupInfo };
  backup_manifest_get: { req: BackupIdRequest; res: BackupManifestView };
  backup_test_restore: { req: BackupIdRequest; res: BackupTestRestoreResponse };
  backup_restore: { req: BackupRestoreRequest; res: BackupRestoreResponse };
  backup_settings_get: { req: Record<string, never>; res: BackupSettings };
  backup_settings_update: { req: BackupSettingsUpdateRequest; res: BackupSettings };
  integrity_check_run: { req: Record<string, never>; res: IntegrityRunResponse };
  maintenance_run: { req: Record<string, never>; res: MaintenanceRunResponse };
  label_templates_list: { req: Record<string, never>; res: LabelTemplate[] };
  label_template_save: { req: LabelTemplateSaveRequest; res: LabelTemplate };
  labels_sheet_preview: { req: LabelsSheetRequest; res: LabelSheetPreview };
  labels_sheet_print: { req: LabelsSheetPrintRequest; res: LabelsPrintResult };
  labels_decode: { req: { code: string }; res: LabelDecodeResult };
  label_counts_posted: { req: Record<string, never>; res: LabelCountOption[] };
  printers_setup: { req: Record<string, never>; res: PrinterSetup };
  templates_list: { req: Record<string, never>; res: DocumentTemplate[] };
  template_save: { req: TemplateSaveRequest; res: DocumentTemplate };
  print_log_list: { req: PrintLogListFilter; res: PrintLogRow[] };
  sales_invoice_new_draft: { req: InvoiceNewDraftRequest; res: InvoiceDraft };
  sales_invoice_save_draft: { req: InvoiceSaveDraftRequest; res: SavedDraft };
  sales_invoice_list_drafts: { req: Record<string, never>; res: SavedDraft[] };
  sales_invoice_validate: { req: InvoiceValidateRequest; res: InvoiceValidateResult };
  sales_invoice_post: { req: InvoicePostRequest; res: SalesInvoice };
  sales_invoice_get: { req: InvoiceGetRequest; res: SalesInvoice };
  sales_invoice_search: { req: InvoiceSearchRequest; res: SalesInvoice[] };
  sales_invoice_void: { req: InvoiceVoidRequest; res: SalesInvoice };
  sales_invoice_print: { req: SalesInvoicePrintRequest; res: PrintPreviewResult };
  sales_day_summary: { req: DaySummaryRequest; res: DaySummary };
  cash_up_create: { req: CashUpCreateRequest; res: CashUpDraft };
  cash_up_post: { req: CashUpPostRequest; res: CashUp };
  customers_card: { req: { id: number }; res: CustomerCard };
  ar_ledger: { req: ArLedgerRequest; res: ArEntry[] };
  ar_open_items: { req: ArOpenItemsRequest; res: ArOpenItem[] };
  ar_ageing: { req: ArAgeingRequest; res: ArAgeingResult };
  receipt_validate: { req: ReceiptValidateRequest; res: ReceiptValidateResult };
  receipt_post: { req: ReceiptPostRequest; res: ReceiptPostResult };
  customer_note_post: { req: CustomerNotePostRequest; res: CustomerNotePostResult };
  ar_write_off: { req: ArWriteOffRequest; res: ArWriteOffResult };
  supplier_note_post: { req: SupplierNotePostRequest; res: SupplierNotePostResult };
  print_preview: { req: PrintPreviewRequest; res: PrintPreviewResult };
  report_run: { req: ReportRunRequest; res: ReportResult };
  report_export: { req: ReportExportRequest; res: ReportExportResult };
  report_print: { req: ReportPrintRequest; res: PrintPreviewResult };
  report_presets_list: { req: Record<string, never>; res: ReportPreset[] };
  report_presets_save: { req: ReportPresetSaveRequest; res: ReportPreset };
  dashboard_get: { req: Record<string, never>; res: DashboardData };
  backup_list: { req: Record<string, never>; res: BackupListView };
  masters_import_preview: { req: MastersImportPreviewRequest; res: MastersImportPreviewResponse };
  masters_import_apply: { req: MastersImportApplyRequest; res: MastersImportApplyResponse };
  proto_demo_users: { req: Record<string, never>; res: DemoUser[] };
  proto_session_get: { req: Record<string, never>; res: Session };
}

export type ImplementedCommand = keyof CommandMap;
