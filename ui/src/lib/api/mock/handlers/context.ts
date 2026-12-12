import { hasAnyPermission } from '../../../session/permissions';
import { ApiFault } from '../../transport';
import type { ApiErrorCode, CommandMap, ImplementedCommand } from '../../types';
import type { DbState, StoredUser } from '../db';

export interface Ctx {
  db: DbState;
  user: StoredUser | null;
  permissions: string[];
  token: string | null;
  now: () => number;
}

export type Handler<C extends ImplementedCommand> = (
  ctx: Ctx,
  req: CommandMap[C]['req'],
) => CommandMap[C]['res'];

export type HandlerTable = { [C in ImplementedCommand]?: Handler<C> };

export function fail(
  code: ApiErrorCode,
  message: string,
  details?: Record<string, unknown>,
): never {
  throw new ApiFault({ code, message, details });
}

/** Every handler checks permissions first, the way sl-app will (CLAUDE.md rule 5). */
export function requireSession(ctx: Ctx): StoredUser {
  if (!ctx.user) fail('AUTH_INVALID', 'Your session has ended. Please sign in again.');
  return ctx.user;
}

export function requirePermission(ctx: Ctx, ...anyOf: string[]): StoredUser {
  const user = requireSession(ctx);
  if (!hasAnyPermission(ctx.permissions, anyOf)) {
    fail('FORBIDDEN', 'You do not have permission to do this.', { required: anyOf });
  }
  return user;
}
