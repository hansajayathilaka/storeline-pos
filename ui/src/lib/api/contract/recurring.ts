// F16-FR-024 recurring voucher templates and due months. The shapes are the backend's generated DTOs,
// re-exported so the screens and the bridge share one definition (cargo xtask codegen keeps them in step).
export type { RecurringTemplate } from '../generated/RecurringTemplate';
export type { RecurringTemplateInput } from '../generated/RecurringTemplateInput';
export type { RecurringLine } from '../generated/RecurringLine';
export type { RecurringLineInput } from '../generated/RecurringLineInput';
export type { RecurringTemplatesResponse } from '../generated/RecurringTemplatesResponse';
export type { RecurringTemplateCreateRequest } from '../generated/RecurringTemplateCreateRequest';
export type { RecurringTemplateUpdateRequest } from '../generated/RecurringTemplateUpdateRequest';
export type { RecurringGenerateRequest } from '../generated/RecurringGenerateRequest';
export type { RecurringGenerateResponse } from '../generated/RecurringGenerateResponse';
export type { RecurringInstance } from '../generated/RecurringInstance';
export type { RecurringInstancesRequest } from '../generated/RecurringInstancesRequest';
export type { RecurringInstancesResponse } from '../generated/RecurringInstancesResponse';
export type { RecurringPostRequest } from '../generated/RecurringPostRequest';
export type { RecurringSkipRequest } from '../generated/RecurringSkipRequest';
