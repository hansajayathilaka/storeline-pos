// F16 manual vouchers and the general journal (F16-FR-020..023): payment (PV-), receipt (RV-),
// transfer (DEP-) and journal (JV-) entries, the voucher register and the journal register.
// The shapes are the backend's generated DTOs, re-exported so the screens and the bridge share one
// definition (cargo xtask codegen keeps them in step).
export type { GlVoucher } from '../generated/GlVoucher';
export type { GlVoucherLine } from '../generated/GlVoucherLine';
export type { GlVoucherLineInput } from '../generated/GlVoucherLineInput';
export type { GlVoucherPostRequest } from '../generated/GlVoucherPostRequest';
export type { GlVoucherReverseRequest } from '../generated/GlVoucherReverseRequest';
export type { GlVoucherGetRequest } from '../generated/GlVoucherGetRequest';
export type { GlVouchersListRequest } from '../generated/GlVouchersListRequest';
export type { GlVouchersListResponse } from '../generated/GlVouchersListResponse';
export type { JournalEntry } from '../generated/JournalEntry';
export type { JournalLine } from '../generated/JournalLine';
export type { JournalLineInput } from '../generated/JournalLineInput';
export type { GlJournalPostRequest } from '../generated/GlJournalPostRequest';
export type { GlJournalReverseRequest } from '../generated/GlJournalReverseRequest';
export type { ScheduledReversal } from '../generated/ScheduledReversal';
export type { JournalReversalsRunResponse } from '../generated/JournalReversalsRunResponse';
export type { DayBook } from '../generated/DayBook';
export type { DayBookRequest } from '../generated/DayBookRequest';
