// F16 ledger screens: bank and cash accounts, the cash and bank books and the bank reconciliation
// (F16-FR-003, F16-FR-030, F16-FR-032). The shapes are the backend's generated DTOs, re-exported so
// the screens and the bridge share one definition (cargo xtask codegen keeps them in step).
export type { AccountBook } from '../generated/AccountBook';
export type { AccountBookRequest } from '../generated/AccountBookRequest';
export type { BookLine } from '../generated/BookLine';
export type { BankRecAdjustmentRequest } from '../generated/BankRecAdjustmentRequest';
export type { BankRecFinishRequest } from '../generated/BankRecFinishRequest';
export type { BankRecIdRequest } from '../generated/BankRecIdRequest';
export type { BankRecLine } from '../generated/BankRecLine';
export type { BankRecListRequest } from '../generated/BankRecListRequest';
export type { BankRecListResponse } from '../generated/BankRecListResponse';
export type { BankRecStartRequest } from '../generated/BankRecStartRequest';
export type { BankRecToggleRequest } from '../generated/BankRecToggleRequest';
export type { BankReconciliation } from '../generated/BankReconciliation';
export type { BankReconciliationDetail } from '../generated/BankReconciliationDetail';
export type { BankAccountCreateRequest } from '../generated/BankAccountCreateRequest';
export type { BankAccountUpdateRequest } from '../generated/BankAccountUpdateRequest';
export type { CashAccount } from '../generated/CashAccount';
export type { CashAccountCreateRequest } from '../generated/CashAccountCreateRequest';
export type { CashAccountUpdateRequest } from '../generated/CashAccountUpdateRequest';
export type { CashAccountsListRequest } from '../generated/CashAccountsListRequest';

/** A bank of the reference list (kind `BANK`) with its id, for choosing the bank of an account. */
export interface BankRef {
  id: number;
  name: string;
}
