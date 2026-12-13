import { adminHandlers } from './admin';
import { authHandlers } from './auth';
import type { HandlerTable } from './context';
import { dashboardHandlers } from './dashboard';
import { grnHandlers } from './grn';
import { itemHandlers } from './items';
import { masterHandlers } from './master';
import { payablesHandlers } from './payables';
import { receivablesHandlers } from './receivables';
import { reportsHandlers } from './reports';
import { salesHandlers } from './sales';
import { stockHandlers } from './stock';

/** Later slices add their handler tables here. */
export const handlers: HandlerTable = {
  ...authHandlers,
  ...adminHandlers,
  ...masterHandlers,
  ...itemHandlers,
  ...stockHandlers,
  ...receivablesHandlers,
  ...payablesHandlers,
  ...salesHandlers,
  ...grnHandlers,
  ...reportsHandlers,
  ...dashboardHandlers,
};
