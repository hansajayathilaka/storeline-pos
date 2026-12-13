import { adminHandlers } from './admin';
import { authHandlers } from './auth';
import type { HandlerTable } from './context';
import { dashboardHandlers } from './dashboard';
import { masterHandlers } from './master';
import { salesHandlers } from './sales';

/** Later slices add their handler tables here. */
export const handlers: HandlerTable = {
  ...authHandlers,
  ...adminHandlers,
  ...masterHandlers,
  ...salesHandlers,
  ...dashboardHandlers,
};
