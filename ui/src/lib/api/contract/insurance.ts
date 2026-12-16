// F09 insurance claim bills (slice 8). A bill is a claim document: it has no effect on stock, receivables,
// the ledger or commission (F09-FR-002). Shaped like the backend DTOs; money is cents, quantity thousandths.
import type { Cents, Ymd } from './common';
import type { InvoiceLine } from './documents';

export type InsuranceBillStatus = 'DRAFT' | 'ISSUED' | 'CANCELLED';

/** The typed header of a bill. A chosen customer supplies the claimant's name, address and phone. */
export interface InsuranceBillHeader {
  business_date: Ymd;
  customer_id: number | null;
  claimant_name: string;
  claimant_address: string;
  claimant_phone: string;
  insurer_name: string;
  policy_no: string;
  claim_no: string;
  vehicle_no: string;
  vehicle_model: string;
  notes: string;
}

export interface InsuranceBill {
  id: number;
  /** `INS-000001`; `null` for a draft. */
  number: string | null;
  revision: number;
  status: InsuranceBillStatus;
  business_date: Ymd;
  customer_id: number | null;
  claimant_name: string;
  claimant_address: string;
  claimant_phone: string;
  insurer_name: string;
  policy_no: string;
  claim_no: string;
  vehicle_no: string;
  vehicle_model: string;
  salesperson_user_id: number;
  salesperson_name: string;
  gross: Cents;
  discount: Cents;
  net_total: Cents;
  notes: string;
  superseded_by: number | null;
  cancel_reason: string | null;
  /** Sales invoices this bill was made from (F09-FR-003). */
  invoice_ids: number[];
  printed_count: number;
  lines: InvoiceLine[];
  editable: boolean;
  can_revise: boolean;
  can_cancel: boolean;
  row_version: number;
}

/** One row of the bill report (F09-FR-006). */
export interface InsuranceBillSummary {
  id: number;
  number: string | null;
  revision: number;
  status: InsuranceBillStatus;
  business_date: Ymd;
  claimant_name: string;
  insurer_name: string;
  claim_no: string;
  salesperson_user_id: number;
  net_total: Cents;
}

export interface InsuranceBillSearchRequest {
  /** Number, claim number or claimant name. */
  query?: string;
  insurer_name?: string;
  customer_id?: number;
  status?: InsuranceBillStatus;
  from?: Ymd;
  to?: Ymd;
  limit?: number;
}

export interface InsuranceBillCreateRequest {
  client_request_id: string;
  header: InsuranceBillHeader;
  lines: InvoiceLine[];
}

export interface InsuranceBillUpdateRequest {
  bill_id: number;
  header: InsuranceBillHeader;
  lines: InvoiceLine[];
}

export interface InsuranceBillIdRequest {
  bill_id: number;
}

export interface InsuranceBillCancelRequest {
  bill_id: number;
  reason: string;
}

export interface InsuranceBillFromInvoiceRequest {
  client_request_id: string;
  invoice_id: number;
}

/** The text of a bill as printed (one copy; the printed count goes up by one). */
export interface InsurancePrintResult {
  content: string;
  copy_no: number;
}
