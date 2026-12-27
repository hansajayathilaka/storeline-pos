import { adminHandlers } from './admin';
import { auditHandlers } from './audit';
import { authHandlers } from './auth';
import { backupHandlers } from './backup';
import { chequeHandlers } from './cheques';
import type { HandlerTable } from './context';
import { dashboardHandlers } from './dashboard';
import { grnHandlers } from './grn';
import { itemHandlers } from './items';
import { labelHandlers } from './labels';
import { masterHandlers } from './master';
import { mechanicHandlers } from './mechanics';
import { payablesHandlers } from './payables';
import { printerHandlers } from './printers';
import { quotationHandlers } from './quotations';
import { receivablesHandlers } from './receivables';
import { refdataHandlers } from './refdata';
import { reportsHandlers } from './reports';
import { returnHandlers } from './returns';
import { salesHandlers } from './sales';
import { stockHandlers } from './stock';

/** Later slices add their handler table here. */
export const handlers: HandlerTable = {
  ...authHandlers,
  ...adminHandlers,
  ...masterHandlers,
  ...refdataHandlers,
  ...itemHandlers,
  ...stockHandlers,
  ...receivablesHandlers,
  ...payablesHandlers,
  ...salesHandlers,
  ...grnHandlers,
  ...quotationHandlers,
  ...returnHandlers,
  ...chequeHandlers,
  ...mechanicHandlers,
  ...auditHandlers,
  ...backupHandlers,
  ...labelHandlers,
  ...printerHandlers,
  ...reportsHandlers,
  ...dashboardHandlers,
};
