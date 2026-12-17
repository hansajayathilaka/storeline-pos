// F17 tax (optional, off by default): settings and enablement, tax codes and rates, the tax
// reports and the tax settlement voucher (F17 §8). The shapes are the backend's generated DTOs.
export type { TaxSettingsView } from '../generated/TaxSettingsView';
export type { TaxSettingsUpdateRequest } from '../generated/TaxSettingsUpdateRequest';
export type { TaxEnableRequest } from '../generated/TaxEnableRequest';
export type { TaxEnableResponse } from '../generated/TaxEnableResponse';
export type { TaxCode } from '../generated/TaxCode';
export type { TaxRate } from '../generated/TaxRate';
export type { TaxCodeCreateRequest } from '../generated/TaxCodeCreateRequest';
export type { TaxCodeUpdateRequest } from '../generated/TaxCodeUpdateRequest';
export type { TaxCodeIdRequest } from '../generated/TaxCodeIdRequest';
export type { TaxCodesListRequest } from '../generated/TaxCodesListRequest';
export type { TaxCodesResponse } from '../generated/TaxCodesResponse';
export type { TaxRateAddRequest } from '../generated/TaxRateAddRequest';
export type { TaxReportRequest } from '../generated/TaxReportRequest';
export type { TaxReport } from '../generated/TaxReport';
export type { TaxReportLine } from '../generated/TaxReportLine';
export type { TaxSummary } from '../generated/TaxSummary';
export type { TaxSettleRequest } from '../generated/TaxSettleRequest';
export type { TaxSettlementPreview } from '../generated/TaxSettlementPreview';
export type { TaxSettlementPreviewRequest } from '../generated/TaxSettlementPreviewRequest';
