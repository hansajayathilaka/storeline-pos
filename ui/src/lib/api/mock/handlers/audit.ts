import type { AuditEntry, AuditPage } from '../../types';
import { fail, requirePermission, type Ctx, type HandlerTable } from './context';

/** F21: append one audit row. Every mutation may call this; there is no update or delete. */
export function writeAudit(ctx: Ctx, action: string, entity: string, detail: string): void {
  const user = ctx.user;
  if (!user) return;
  const entry: AuditEntry = {
    id: ctx.db.audit_log.reduce((a, e) => Math.max(a, e.id), 0) + 1,
    at: new Date(ctx.now()).toISOString(),
    user_code: user.code,
    action,
    entity,
    detail,
  };
  ctx.db.audit_log.push(entry);
}

export const auditHandlers: HandlerTable = {
  audit_search(ctx, req) {
    requirePermission(ctx, 'audit.view');
    const filter = req.filter;
    const query = (filter.query ?? '').trim().toLowerCase();
    const rows = ctx.db.audit_log
      .filter((e) => {
        if (filter.user_code && e.user_code !== filter.user_code) return false;
        if (filter.action && e.action !== filter.action) return false;
        if (filter.entity && e.entity !== filter.entity) return false;
        const day = e.at.slice(0, 10);
        if (filter.from && day < filter.from) return false;
        if (filter.to && day > filter.to) return false;
        if (query) {
          const hay = `${e.user_code} ${e.action} ${e.entity} ${e.detail}`.toLowerCase();
          if (!hay.includes(query)) return false;
        }
        return true;
      })
      .slice()
      .sort((a, b) => b.at.localeCompare(a.at) || b.id - a.id);
    const limit = Math.max(1, Math.min(req.limit ?? 50, 200));
    const offset = Math.max(0, req.offset ?? 0);
    const page: AuditPage = {
      rows: structuredClone(rows.slice(offset, offset + limit)),
      total: rows.length,
      limit,
      offset,
    };
    return page;
  },
};

export { fail };
