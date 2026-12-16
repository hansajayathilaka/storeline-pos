// Hand-written DTOs shaped like the ts-rs output we expect (plan §6, PA-15: snake_case, number for i64).
// Deleted when `generated/` exists (cargo xtask codegen). Screens import only via ../types.

export type Cents = number; // Money, i64 cents
export type Milli = number; // Qty, i64 thousandths
export type Bp = number; // percent, basis points
export type Ymd = string; // 'YYYY-MM-DD' business date
export type Iso = string; // UTC timestamp

export interface FieldError {
  field: string;
  line_no?: number;
  code: string;
  message: string;
}

export type ApiErrorCode =
  | 'VALIDATION'
  | 'FORBIDDEN'
  | 'NOT_FOUND'
  | 'CONFLICT'
  | 'AUTH_INVALID'
  | 'AUTH_LOCKED'
  | 'AUTH_REQUIRED'
  | 'SETUP_REQUIRED'
  | 'LAST_OWNER'
  | 'PERIOD_CLOSED'
  | 'APPROVAL_REQUIRED'
  | 'PRINT_FAILED'
  | 'NOT_IMPLEMENTED'
  | 'INTERNAL';

export interface ApiError {
  code: ApiErrorCode;
  message: string;
  details?: Record<string, unknown>;
}

export interface Warning {
  code:
    | 'STOCK_NEGATIVE_WARNING'
    | 'CREDIT_LIMIT_WARNING'
    | 'CREDIT_OVERDUE_WARNING'
    | 'CUSTOMER_ON_HOLD_WARNING'
    | 'GRN_DUPLICATE_SUPPLIER_INVOICE'
    | 'GRN_TOTAL_MISMATCH';
  key: string;
  message: string;
  details: Record<string, string | number>;
}

export interface ValidateResponse<T> {
  totals: T;
  warnings: Warning[];
  errors: FieldError[];
}
