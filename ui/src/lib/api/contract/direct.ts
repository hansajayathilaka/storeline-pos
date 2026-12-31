// Backend commands a screen calls with the generated contract types as they are. The bridge sends the
// request unchanged (./bridge/routes `directRoutes`), so there is no second, hand-written shape to keep
// in step. Use this list for a new command unless the screen needs another shape or a name lookup.
import type { Commands } from '../generated/commands';

export const DIRECT_COMMANDS = [
  // F01 users and sign-in
  'auth_change_secret',
  'auth_recover_owner',
  'roles_create',
  'users_unlock',
  // F04 items
  'items_generate_barcode',
  // F08 quotations
  'quotation_cancel',
  'quotation_duplicate',
  'quotation_issue',
  // F10 customers and receipts
  'ar_balances',
  'customers_deactivate',
  'receipt_reverse',
  // F12 suppliers and payables
  'ap_balances',
  'supplier_bill_post',
  'supplier_payment_post',
  'supplier_payment_reverse',
  'suppliers_create',
  'suppliers_update',
  // F13 goods received and purchase returns
  'grn_reverse',
  'purchase_return_from_grn',
  'purchase_return_post',
  'purchase_return_save_draft',
  // F15 mechanics and commission
  'commission_schemes_create',
  'commission_schemes_list',
  'commission_schemes_update',
  'mechanics_update',
  // F16 chart of accounts
  'gl_accounts_create',
  'gl_accounts_update',
  // F19 printers
  'document_printer_map_set',
  'print_document',
  'printer_profile_save',
  'printer_test',
] as const satisfies readonly (keyof Commands)[];

export type DirectCommand = (typeof DIRECT_COMMANDS)[number];

export type DirectCommandMap = {
  [K in DirectCommand]: { req: Commands[K]['req']; res: Commands[K]['res'] };
};
