import type { PermissionDef, Role, RoleCode } from '../../types';

const COLS: RoleCode[] = ['OWNER', 'MANAGER', 'CASHIER', 'STOREKEEPER', 'ACCOUNTANT'];

/**
 * users-and-roles §2. Letters: O Owner, M Manager, C Cashier, S Storekeeper, A Accountant.
 * Limited (◐) rights are modelled as their own narrower keys: `customers.create`, `reports.sales.own_day`.
 */
const MATRIX: [string, string, string][] = [
  ['sales.invoice.create', 'OMC', 'Create and post sales invoices'],
  ['sales.invoice.price_below_cost', 'OM', 'Sell below the price floor'],
  ['sales.invoice.void', 'OM', 'Void a same-day invoice'],
  ['sales.cash_up.approve', 'OM', 'Approve a cash-up difference'],
  ['sales.return.create', 'OMC', 'Create sales returns'],
  ['sales.return.without_invoice', 'OM', 'Return without an invoice'],
  ['sales.quotation.*', 'OMC', 'Quotations and proformas'],
  ['sales.insurance_bill.*', 'OMC', 'Insurance bills'],
  ['sales.reprint', 'OMCA', 'Reprint documents'],
  ['items.view_cost', 'OMSA', 'See item cost and margin'],
  ['items.edit', 'OMS', 'Create and edit items'],
  ['items.edit_price', 'OM', 'Change selling prices'],
  ['items.last_cost.approve', 'O', 'Approve a manual last-cost change'],
  ['stock.receive', 'OMS', 'GRN and purchase returns'],
  ['stock.count', 'OMS', 'Stock counts'],
  ['stock.adjust.approve', 'OM', 'Approve stock adjustments'],
  ['labels.print', 'OMCS', 'Print price tags and labels'],
  ['customers.edit', 'OMA', 'Edit customers'],
  ['customers.create', 'OMCA', 'Quick-create customers (limited edit right)'],
  ['receivables.receipt', 'OMCA', 'Customer receipts'],
  ['receivables.adjust', 'OMA', 'Receivable adjustments'],
  ['receivables.write_off', 'OM', 'Write off small customer balances'],
  ['cheques.manage', 'OMA', 'Deposit, clear and return cheques'],
  ['suppliers.edit', 'OMSA', 'Edit suppliers'],
  ['payables.payment', 'OMA', 'Supplier payments'],
  ['payables.adjust', 'OMA', 'Payable adjustments'],
  ['mechanics.manage', 'OMA', 'Manage mechanics'],
  ['commission.pay', 'OMA', 'Pay mechanic commission'],
  ['gl.view', 'OA', 'View the ledger, books and trial balance'],
  ['gl.accounts.manage', 'O', 'Manage the chart, bank and cash accounts'],
  ['gl.bank.reconcile', 'OMA', 'Reconcile bank accounts'],
  ['gl.voucher', 'OA', 'Payment and receipt vouchers'],
  ['gl.journal', 'OA', 'Journal entries'],
  ['gl.period.close', 'OA', 'Close accounting periods'],
  ['gl.year.close', 'O', 'Close the financial year'],
  ['documents.backdate', 'OMA', 'Back-date documents'],
  ['reports.sales', 'OMA', 'Sales reports'],
  ['reports.sales.own_day', 'C', 'Own-day sales summary (limited)'],
  ['reports.profit', 'OMA', 'Profit and margin reports'],
  ['reports.export', 'OMA', 'Export reports'],
  ['settings.*', 'O', 'Company profile and settings'],
  ['users.*', 'O', 'Manage users'],
  ['roles.*', 'O', 'Manage roles and permissions'],
  ['backup.run', 'OMCSA', 'Run a backup'],
  ['backup.restore', 'O', 'Restore a backup'],
  ['audit.view', 'O', 'View the audit log'],
];

const ROLE_NAMES: Record<RoleCode, string> = {
  OWNER: 'Owner',
  MANAGER: 'Manager',
  CASHIER: 'Cashier',
  STOREKEEPER: 'Storekeeper',
  ACCOUNTANT: 'Accountant',
};

const LETTER: Record<RoleCode, string> = {
  OWNER: 'O',
  MANAGER: 'M',
  CASHIER: 'C',
  STOREKEEPER: 'S',
  ACCOUNTANT: 'A',
};

export function buildRoles(): Role[] {
  return COLS.map((code) => ({
    code,
    name: ROLE_NAMES[code],
    permissions: MATRIX.filter(([, who]) => who.includes(LETTER[code])).map(([key]) => key),
    allows_pin: true,
    idle_minutes: code === 'CASHIER' ? 15 : 60,
  }));
}

export function buildPermissionCatalogue(): PermissionDef[] {
  return MATRIX.map(([key, , description]) => ({
    key,
    module: key.split('.')[0] ?? key,
    description,
  }));
}
