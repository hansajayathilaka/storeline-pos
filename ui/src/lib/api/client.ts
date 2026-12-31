import {
  demo as runtimeDemo,
  prototypeTools as runtimePrototypeTools,
  transport as runtimeTransport,
} from './runtime';
import { isPrototypeTransport, isTokenTransport, type Transport } from './transport';
import type { DirectCommand } from './contract/direct';
import type { CommandMap, DemoUser, ImplementedCommand, Session } from './types';

function invoke<C extends ImplementedCommand>(
  tr: Transport,
  cmd: C,
  req: CommandMap[C]['req'],
): Promise<CommandMap[C]['res']> {
  return tr.call<CommandMap[C]['req'], CommandMap[C]['res']>(cmd, req);
}

const none = {} as Record<string, never>;

/** Typed client over a Transport. Screens call `api.<area>.<method>`; they never see the transport. */
export function createApi(tr: Transport) {
  return {
    /** A backend command with the generated contract types, sent as it is (contract/direct.ts). */
    direct: <C extends DirectCommand>(
      cmd: C,
      req: CommandMap[C]['req'],
    ): Promise<CommandMap[C]['res']> => invoke(tr, cmd, req),
    setToken(token: string | null): void {
      if (isTokenTransport(tr)) tr.setToken(token);
    },
    /**
     * True when this client keeps the session token itself (mock, HTTP). The Tauri
     * shell keeps it in Rust, so the webview never holds a token to send or revoke.
     */
    holdsSessionToken(): boolean {
      return isTokenTransport(tr);
    },
    auth: {
      /** Public first-run check: true while no Owner exists (the setup screen is shown instead of sign-in). */
      status: () => invoke(tr, 'app_status', none),
      /** First run only. The response's session is the Owner's: the store adopts it after the recovery code is acknowledged. */
      setupOwner: (req: CommandMap['auth_setup_owner']['req']) =>
        invoke(tr, 'auth_setup_owner', req),
      login: (req: CommandMap['auth_login']['req']) => invoke(tr, 'auth_login', req),
      logout: () => invoke(tr, 'auth_logout', none),
      approve: (req: CommandMap['auth_approve']['req']) => invoke(tr, 'auth_approve', req),
      /**
       * The current session after a reload. The prototype backend answers through its own
       * helper; Tauri and HTTP use the contract command `auth_session`.
       */
      restoreSession: (): Promise<Session> =>
        isPrototypeTransport(tr)
          ? invoke(tr, 'proto_session_get', none)
          : invoke(tr, 'auth_session', none),
      /** Demo accounts for the login form. Only the prototype backend has them (no other transport calls the helper). */
      demoUsers: (): Promise<DemoUser[]> =>
        isPrototypeTransport(tr) ? invoke(tr, 'proto_demo_users', none) : Promise.resolve([]),
    },
    admin: {
      users: () => invoke(tr, 'users_list', none),
      createUser: (req: CommandMap['users_create']['req']) => invoke(tr, 'users_create', req),
      updateUser: (req: CommandMap['users_update']['req']) => invoke(tr, 'users_update', req),
      deactivateUser: (req: CommandMap['users_deactivate']['req']) =>
        invoke(tr, 'users_deactivate', req),
      resetUserSecret: (req: CommandMap['users_reset_secret']['req']) =>
        invoke(tr, 'users_reset_secret', req),
      roles: () => invoke(tr, 'roles_list', none),
      updateRole: (req: CommandMap['roles_update']['req']) => invoke(tr, 'roles_update', req),
      permissionCatalogue: () => invoke(tr, 'permissions_catalogue', none),
      company: () => invoke(tr, 'company_get', none),
      updateCompany: (req: CommandMap['company_update']['req']) =>
        invoke(tr, 'company_update', req),
      settings: () => invoke(tr, 'settings_get_all', none),
      updateSettings: (req: CommandMap['settings_update']['req']) =>
        invoke(tr, 'settings_update', req),
      numberSeries: () => invoke(tr, 'number_series_list', none),
      updateNumberSeries: (req: CommandMap['number_series_update']['req']) =>
        invoke(tr, 'number_series_update', req),
      printerProfiles: () => invoke(tr, 'printer_profiles_list', none),
      backups: () => invoke(tr, 'backup_list', none),
      runBackup: () => invoke(tr, 'backup_run', none),
      verifyBackup: (req: CommandMap['backup_verify']['req']) => invoke(tr, 'backup_verify', req),
      backupManifest: (req: CommandMap['backup_manifest_get']['req']) =>
        invoke(tr, 'backup_manifest_get', req),
      testRestore: (req: CommandMap['backup_test_restore']['req']) =>
        invoke(tr, 'backup_test_restore', req),
      restoreBackup: (req: CommandMap['backup_restore']['req']) =>
        invoke(tr, 'backup_restore', req),
      backupSettings: () => invoke(tr, 'backup_settings_get', none),
      updateBackupSettings: (req: CommandMap['backup_settings_update']['req']) =>
        invoke(tr, 'backup_settings_update', req),
      integrityCheck: () => invoke(tr, 'integrity_check_run', none),
      maintenance: () => invoke(tr, 'maintenance_run', none),
    },
    audit: {
      search: (req: CommandMap['audit_search']['req']) => invoke(tr, 'audit_search', req),
    },
    /** F22 master-data package import (owner only): check, then import. */
    masters: {
      preview: (req: CommandMap['masters_import_preview']['req']) =>
        invoke(tr, 'masters_import_preview', req),
      apply: (req: CommandMap['masters_import_apply']['req']) =>
        invoke(tr, 'masters_import_apply', req),
    },
    quotations: {
      newDraft: () => invoke(tr, 'quotation_new_draft', none),
      validate: (req: CommandMap['quotation_validate']['req']) =>
        invoke(tr, 'quotation_validate', req),
      save: (req: CommandMap['quotation_save']['req']) => invoke(tr, 'quotation_save', req),
      list: (req: CommandMap['quotation_list']['req']) => invoke(tr, 'quotation_list', req),
      get: (req: CommandMap['quotation_get']['req']) => invoke(tr, 'quotation_get', req),
      convert: (req: CommandMap['quotation_convert_to_invoice']['req']) =>
        invoke(tr, 'quotation_convert_to_invoice', req),
    },
    returns: {
      fromInvoice: (req: CommandMap['sales_return_from_invoice']['req']) =>
        invoke(tr, 'sales_return_from_invoice', req),
      validate: (req: CommandMap['sales_return_validate']['req']) =>
        invoke(tr, 'sales_return_validate', req),
      post: (req: CommandMap['sales_return_post']['req']) => invoke(tr, 'sales_return_post', req),
      list: (req: CommandMap['sales_return_list']['req']) => invoke(tr, 'sales_return_list', req),
    },
    cheques: {
      search: (req: CommandMap['cheques_search']['req']) => invoke(tr, 'cheques_search', req),
      action: (req: CommandMap['cheque_action']['req']) => invoke(tr, 'cheque_action', req),
    },
    bankAccounts: {
      list: (req: CommandMap['bank_accounts_list']['req']) => invoke(tr, 'bank_accounts_list', req),
      create: (req: CommandMap['bank_accounts_create']['req']) =>
        invoke(tr, 'bank_accounts_create', req),
      update: (req: CommandMap['bank_accounts_update']['req']) =>
        invoke(tr, 'bank_accounts_update', req),
    },
    /** The banks a bank account is held at (reference `BANK`): id and name, active banks only. */
    bankRefs: () => invoke(tr, 'bank_refs_list', none),
    /** The chart of accounts (F16), for the account a note line posts to. */
    gl: {
      accounts: (req: CommandMap['gl_accounts_list']['req']) => invoke(tr, 'gl_accounts_list', req),
      /** F19: a posted voucher or journal entry as a print preview (its copy is logged). */
      printVoucher: (req: CommandMap['gl_voucher_print']['req']) =>
        invoke(tr, 'gl_voucher_print', req),
      printJournal: (req: CommandMap['gl_journal_print']['req']) =>
        invoke(tr, 'gl_journal_print', req),
    },
    cashAccounts: {
      list: (req: CommandMap['cash_accounts_list']['req']) => invoke(tr, 'cash_accounts_list', req),
      create: (req: CommandMap['cash_accounts_create']['req']) =>
        invoke(tr, 'cash_accounts_create', req),
      update: (req: CommandMap['cash_accounts_update']['req']) =>
        invoke(tr, 'cash_accounts_update', req),
    },
    /** F16-FR-030 cash book and bank book. */
    books: {
      cash: (req: CommandMap['cash_book']['req']) => invoke(tr, 'cash_book', req),
      bank: (req: CommandMap['bank_book']['req']) => invoke(tr, 'bank_book', req),
    },
    /** F16-FR-032 bank reconciliation. Every write returns the reconciliation's full detail. */
    bankRec: {
      list: (req: CommandMap['bank_rec_list']['req']) => invoke(tr, 'bank_rec_list', req),
      start: (req: CommandMap['bank_rec_start']['req']) => invoke(tr, 'bank_rec_start', req),
      get: (req: CommandMap['bank_rec_get']['req']) => invoke(tr, 'bank_rec_get', req),
      toggle: (req: CommandMap['bank_rec_toggle']['req']) => invoke(tr, 'bank_rec_toggle', req),
      addAdjustment: (req: CommandMap['bank_rec_add_adjustment']['req']) =>
        invoke(tr, 'bank_rec_add_adjustment', req),
      finish: (req: CommandMap['bank_rec_finish']['req']) => invoke(tr, 'bank_rec_finish', req),
      cancel: (req: CommandMap['bank_rec_cancel']['req']) => invoke(tr, 'bank_rec_cancel', req),
      report: (req: CommandMap['bank_rec_report']['req']) => invoke(tr, 'bank_rec_report', req),
    },
    /** F16-FR-024 recurring voucher templates: the Owner maintains them; drafts are generated and posted. */
    recurring: {
      templates: () => invoke(tr, 'recurring_templates_list', none),
      create: (req: CommandMap['recurring_template_create']['req']) =>
        invoke(tr, 'recurring_template_create', req),
      update: (req: CommandMap['recurring_template_update']['req']) =>
        invoke(tr, 'recurring_template_update', req),
      generate: (req: CommandMap['recurring_generate']['req']) =>
        invoke(tr, 'recurring_generate', req),
      instances: (req: CommandMap['recurring_instances_list']['req']) =>
        invoke(tr, 'recurring_instances_list', req),
      post: (req: CommandMap['recurring_instance_post']['req']) =>
        invoke(tr, 'recurring_instance_post', req),
      skip: (req: CommandMap['recurring_instance_skip']['req']) =>
        invoke(tr, 'recurring_instance_skip', req),
    },
    /** F16-FR-020..022 payment, receipt and transfer vouchers (PV-, RV-, DEP-). Writes are checked in Rust. */
    vouchers: {
      list: (req: CommandMap['gl_vouchers_list']['req']) => invoke(tr, 'gl_vouchers_list', req),
      get: (req: CommandMap['gl_voucher_get']['req']) => invoke(tr, 'gl_voucher_get', req),
      post: (req: CommandMap['gl_voucher_post']['req']) => invoke(tr, 'gl_voucher_post', req),
      reverse: (req: CommandMap['gl_voucher_reverse']['req']) =>
        invoke(tr, 'gl_voucher_reverse', req),
    },
    /** F16-FR-023 general journal (JV-) and the journal register (F16-FR-054). */
    journals: {
      register: (req: CommandMap['day_book']['req']) => invoke(tr, 'day_book', req),
      post: (req: CommandMap['gl_journal_post']['req']) => invoke(tr, 'gl_journal_post', req),
      reverse: (req: CommandMap['gl_journal_reverse']['req']) =>
        invoke(tr, 'gl_journal_reverse', req),
      /** Settles the automatic reversals due by today (F16-FR-023). */
      runReversals: () => invoke(tr, 'gl_journal_reversals_run', none),
    },
    /** F17 tax: settings, enablement, tax codes and rates, the tax reports and the settlement voucher. */
    tax: {
      settings: () => invoke(tr, 'tax_settings_get', none),
      updateSettings: (req: CommandMap['tax_settings_update']['req']) =>
        invoke(tr, 'tax_settings_update', req),
      enable: (req: CommandMap['tax_enable']['req']) => invoke(tr, 'tax_enable', req),
      disable: () => invoke(tr, 'tax_disable', none),
      codes: (req: CommandMap['tax_codes_list']['req']) => invoke(tr, 'tax_codes_list', req),
      createCode: (req: CommandMap['tax_codes_create']['req']) =>
        invoke(tr, 'tax_codes_create', req),
      updateCode: (req: CommandMap['tax_codes_update']['req']) =>
        invoke(tr, 'tax_codes_update', req),
      deactivateCode: (req: CommandMap['tax_codes_deactivate']['req']) =>
        invoke(tr, 'tax_codes_deactivate', req),
      addRate: (req: CommandMap['tax_rates_add']['req']) => invoke(tr, 'tax_rates_add', req),
      reportOutput: (req: CommandMap['tax_report_output']['req']) =>
        invoke(tr, 'tax_report_output', req),
      reportInput: (req: CommandMap['tax_report_input']['req']) =>
        invoke(tr, 'tax_report_input', req),
      reportSummary: (req: CommandMap['tax_report_summary']['req']) =>
        invoke(tr, 'tax_report_summary', req),
      settlementPreview: (req: CommandMap['tax_settlement_preview']['req']) =>
        invoke(tr, 'tax_settlement_preview', req),
      settle: (req: CommandMap['tax_settle']['req']) => invoke(tr, 'tax_settle', req),
    },
    /** F16-FR-040..042 fiscal years, periods and the year-end close. Owner-only steps are checked in Rust. */
    periods: {
      list: (req: CommandMap['periods_list']['req']) => invoke(tr, 'periods_list', req),
      setup: (req: CommandMap['periods_setup']['req']) => invoke(tr, 'periods_setup', req),
      close: (req: CommandMap['periods_close']['req']) => invoke(tr, 'periods_close', req),
      reopen: (req: CommandMap['periods_reopen']['req']) => invoke(tr, 'periods_reopen', req),
    },
    yearClose: {
      preview: (req: CommandMap['year_close_preview']['req']) =>
        invoke(tr, 'year_close_preview', req),
      close: (req: CommandMap['year_close']['req']) => invoke(tr, 'year_close', req),
    },
    stockCounts: {
      create: (req: CommandMap['stock_count_create']['req']) =>
        invoke(tr, 'stock_count_create', req),
      addLines: (req: CommandMap['stock_count_add_lines']['req']) =>
        invoke(tr, 'stock_count_add_lines', req),
      scan: (req: CommandMap['stock_count_scan']['req']) => invoke(tr, 'stock_count_scan', req),
      get: (req: CommandMap['stock_count_get']['req']) => invoke(tr, 'stock_count_get', req),
      variance: (req: CommandMap['stock_count_variance']['req']) =>
        invoke(tr, 'stock_count_variance', req),
      post: (req: CommandMap['stock_count_post']['req']) => invoke(tr, 'stock_count_post', req),
      cancel: (req: CommandMap['stock_count_cancel']['req']) =>
        invoke(tr, 'stock_count_cancel', req),
    },
    stockAdjustments: {
      create: (req: CommandMap['stock_adjustment_create']['req']) =>
        invoke(tr, 'stock_adjustment_create', req),
      update: (req: CommandMap['stock_adjustment_update']['req']) =>
        invoke(tr, 'stock_adjustment_update', req),
      get: (req: CommandMap['stock_adjustment_get']['req']) =>
        invoke(tr, 'stock_adjustment_get', req),
      post: (req: CommandMap['stock_adjustment_post']['req']) =>
        invoke(tr, 'stock_adjustment_post', req),
    },
    insurance: {
      create: (req: CommandMap['insurance_bill_create']['req']) =>
        invoke(tr, 'insurance_bill_create', req),
      update: (req: CommandMap['insurance_bill_update']['req']) =>
        invoke(tr, 'insurance_bill_update', req),
      issue: (req: CommandMap['insurance_bill_issue']['req']) =>
        invoke(tr, 'insurance_bill_issue', req),
      revise: (req: CommandMap['insurance_bill_revise']['req']) =>
        invoke(tr, 'insurance_bill_revise', req),
      cancel: (req: CommandMap['insurance_bill_cancel']['req']) =>
        invoke(tr, 'insurance_bill_cancel', req),
      get: (req: CommandMap['insurance_bill_get']['req']) => invoke(tr, 'insurance_bill_get', req),
      search: (req: CommandMap['insurance_bill_search']['req']) =>
        invoke(tr, 'insurance_bill_search', req),
      print: (req: CommandMap['insurance_bill_print']['req']) =>
        invoke(tr, 'insurance_bill_print', req),
      fromInvoice: (req: CommandMap['insurance_bill_from_invoice']['req']) =>
        invoke(tr, 'insurance_bill_from_invoice', req),
    },
    labels: {
      templates: () => invoke(tr, 'label_templates_list', none),
      saveTemplate: (req: CommandMap['label_template_save']['req']) =>
        invoke(tr, 'label_template_save', req),
      preview: (req: CommandMap['labels_sheet_preview']['req']) =>
        invoke(tr, 'labels_sheet_preview', req),
      print: (req: CommandMap['labels_sheet_print']['req']) =>
        invoke(tr, 'labels_sheet_print', req),
      decode: (req: CommandMap['labels_decode']['req']) => invoke(tr, 'labels_decode', req),
      countsPosted: () => invoke(tr, 'label_counts_posted', none),
    },
    printers: {
      setup: () => invoke(tr, 'printers_setup', none),
      templates: () => invoke(tr, 'templates_list', none),
      saveTemplate: (req: CommandMap['template_save']['req']) => invoke(tr, 'template_save', req),
      printLog: (req: CommandMap['print_log_list']['req']) => invoke(tr, 'print_log_list', req),
    },
    reports: {
      run: (req: CommandMap['report_run']['req']) => invoke(tr, 'report_run', req),
      export: (req: CommandMap['report_export']['req']) => invoke(tr, 'report_export', req),
      print: (req: CommandMap['report_print']['req']) => invoke(tr, 'report_print', req),
      presets: () => invoke(tr, 'report_presets_list', none),
      savePreset: (req: CommandMap['report_presets_save']['req']) =>
        invoke(tr, 'report_presets_save', req),
    },
    items: {
      search: (req: CommandMap['items_search']['req']) => invoke(tr, 'items_search', req),
      get: (id: number) => invoke(tr, 'items_get', { id }),
      card: (id: number) => invoke(tr, 'items_card', { id }),
      create: (req: CommandMap['items_create']['req']) => invoke(tr, 'items_create', req),
      update: (req: CommandMap['items_update']['req']) => invoke(tr, 'items_update', req),
      suggestCode: (req: CommandMap['items_suggest_code']['req']) =>
        invoke(tr, 'items_suggest_code', req),
    },
    stock: {
      onHand: (req: CommandMap['stock_on_hand']['req']) => invoke(tr, 'stock_on_hand', req),
      history: (req: CommandMap['stock_history']['req']) => invoke(tr, 'stock_history', req),
      valuation: (req: CommandMap['stock_valuation']['req']) => invoke(tr, 'stock_valuation', req),
    },
    customers: {
      search: (req: CommandMap['customers_search']['req']) => invoke(tr, 'customers_search', req),
      get: (id: number) => invoke(tr, 'customers_get', { id }),
      create: (req: CommandMap['customers_create']['req']) => invoke(tr, 'customers_create', req),
      update: (req: CommandMap['customers_update']['req']) => invoke(tr, 'customers_update', req),
      card: (id: number) => invoke(tr, 'customers_card', { id }),
    },
    ar: {
      openItems: (req: CommandMap['ar_open_items']['req']) => invoke(tr, 'ar_open_items', req),
      ledger: (req: CommandMap['ar_ledger']['req']) => invoke(tr, 'ar_ledger', req),
      ageing: (req: CommandMap['ar_ageing']['req']) => invoke(tr, 'ar_ageing', req),
      /** A customer credit (CN-) or debit (DN-) note (F10-FR-030). Needs receivables.adjust. */
      note: (req: CommandMap['customer_note_post']['req']) => invoke(tr, 'customer_note_post', req),
      /** Write off the small balances to Bad debts; `dry_run` previews (F10-FR-031). */
      writeOff: (req: CommandMap['ar_write_off']['req']) => invoke(tr, 'ar_write_off', req),
    },
    receipts: {
      validate: (req: CommandMap['receipt_validate']['req']) => invoke(tr, 'receipt_validate', req),
      post: (req: CommandMap['receipt_post']['req']) => invoke(tr, 'receipt_post', req),
    },
    mechanics: {
      list: () => invoke(tr, 'mechanics_list', none),
      create: (req: CommandMap['mechanics_create']['req']) => invoke(tr, 'mechanics_create', req),
      overview: () => invoke(tr, 'mechanics_overview', none),
      card: (id: number) => invoke(tr, 'mechanics_card', { id }),
      /** Settle a TIERED mechanic's month (F15-FR-025). */
      tierSettle: (req: CommandMap['mechanics_tier_settle']['req']) =>
        invoke(tr, 'mechanics_tier_settle', req),
      /** Pay every payable commission entry of the mechanic (F15-FR-030). */
      pay: (req: CommandMap['mechanics_pay']['req']) => invoke(tr, 'mechanics_pay', req),
      /** Reverse a commission payment with a reason (F15-FR-030). */
      reversePayment: (req: CommandMap['mechanics_payment_reverse']['req']) =>
        invoke(tr, 'mechanics_payment_reverse', req),
    },
    suppliers: {
      search: (req: CommandMap['suppliers_search']['req']) => invoke(tr, 'suppliers_search', req),
      get: (id: number) => invoke(tr, 'suppliers_get', { id }),
      card: (id: number) => invoke(tr, 'suppliers_card', { id }),
      /** F17-FR-004: the supplier's tax status and tax number. Needs suppliers.edit. */
      setTaxStatus: (req: CommandMap['suppliers_tax_status_set']['req']) =>
        invoke(tr, 'suppliers_tax_status_set', req),
    },
    ap: {
      ledger: (req: CommandMap['ap_ledger']['req']) => invoke(tr, 'ap_ledger', req),
      /** A supplier credit (SCN-) or debit (SDN-) note (F12-FR-030/031). Needs payables.adjust. */
      note: (req: CommandMap['supplier_note_post']['req']) => invoke(tr, 'supplier_note_post', req),
    },
    grn: {
      newDraft: (req: CommandMap['grn_new_draft']['req']) => invoke(tr, 'grn_new_draft', req),
      saveDraft: (req: CommandMap['grn_save_draft']['req']) => invoke(tr, 'grn_save_draft', req),
      calculateLine: (req: CommandMap['grn_calculate_line']['req']) =>
        invoke(tr, 'grn_calculate_line', req),
      validate: (req: CommandMap['grn_validate']['req']) => invoke(tr, 'grn_validate', req),
      post: (req: CommandMap['grn_post']['req']) => invoke(tr, 'grn_post', req),
      get: (req: CommandMap['grn_get']['req']) => invoke(tr, 'grn_get', req),
      search: (req: CommandMap['grn_search']['req']) => invoke(tr, 'grn_search', req),
      print: (req: CommandMap['grn_print']['req']) => invoke(tr, 'grn_print', req),
    },
    refdata: {
      list: () => invoke(tr, 'refdata_list', none),
      entries: (req: CommandMap['refdata_entries']['req']) => invoke(tr, 'refdata_entries', req),
      create: (req: CommandMap['refdata_create']['req']) => invoke(tr, 'refdata_create', req),
      update: (req: CommandMap['refdata_update']['req']) => invoke(tr, 'refdata_update', req),
      deactivate: (req: CommandMap['refdata_deactivate']['req']) =>
        invoke(tr, 'refdata_deactivate', req),
      reactivate: (req: CommandMap['refdata_reactivate']['req']) =>
        invoke(tr, 'refdata_reactivate', req),
      delete: (req: CommandMap['refdata_delete']['req']) => invoke(tr, 'refdata_delete', req),
      merge: (req: CommandMap['refdata_merge']['req']) => invoke(tr, 'refdata_merge', req),
      usage: (req: CommandMap['refdata_usage']['req']) => invoke(tr, 'refdata_usage', req),
    },
    dashboard: { get: () => invoke(tr, 'dashboard_get', none) },
    sales: {
      newDraft: (req: CommandMap['sales_invoice_new_draft']['req']) =>
        invoke(tr, 'sales_invoice_new_draft', req),
      saveDraft: (req: CommandMap['sales_invoice_save_draft']['req']) =>
        invoke(tr, 'sales_invoice_save_draft', req),
      listDrafts: () => invoke(tr, 'sales_invoice_list_drafts', none),
      validate: (req: CommandMap['sales_invoice_validate']['req']) =>
        invoke(tr, 'sales_invoice_validate', req),
      post: (req: CommandMap['sales_invoice_post']['req']) => invoke(tr, 'sales_invoice_post', req),
      get: (req: CommandMap['sales_invoice_get']['req']) => invoke(tr, 'sales_invoice_get', req),
      search: (req: CommandMap['sales_invoice_search']['req']) =>
        invoke(tr, 'sales_invoice_search', req),
      void: (req: CommandMap['sales_invoice_void']['req']) => invoke(tr, 'sales_invoice_void', req),
      print: (req: CommandMap['sales_invoice_print']['req']) =>
        invoke(tr, 'sales_invoice_print', req),
      preview: (req: CommandMap['print_preview']['req']) => invoke(tr, 'print_preview', req),
      daySummary: (req: CommandMap['sales_day_summary']['req']) =>
        invoke(tr, 'sales_day_summary', req),
    },
    cashUp: {
      create: (req: CommandMap['cash_up_create']['req']) => invoke(tr, 'cash_up_create', req),
      post: (req: CommandMap['cash_up_post']['req']) => invoke(tr, 'cash_up_post', req),
    },
  };
}

export type Api = ReturnType<typeof createApi>;

export const api: Api = createApi(runtimeTransport);

/** Prototype-only handle for the demo panel and the "reset demo data" action. */
export const demoControls = runtimeDemo;

/** False in the desktop build (`VITE_PROTOTYPE=false`): no demo accounts, panel or badge. */
export const prototypeTools: boolean = runtimePrototypeTools;
