// Typed access to the real backend (sl-contract) for the bridge. The request and response
// types come from the generated ts-rs output, so a backend DTO change breaks the build here.
import type { CommandName as BackendCommand, Commands } from '../generated/commands';
import { ApiFault, type Transport } from '../transport';
import type { ApiError, ApiErrorCode } from '../types';

export type { BackendCommand };
export type BackendRequest<K extends BackendCommand> = Commands[K]['req'];
export type BackendResponse<K extends BackendCommand> = Commands[K]['res'];

/** Send one backend command through the wrapped transport. Rejections are already `ApiFault`s. */
export function send<K extends BackendCommand>(
  backend: Transport,
  cmd: K,
  req: BackendRequest<K>,
): Promise<BackendResponse<K>> {
  return backend.call<BackendRequest<K>, BackendResponse<K>>(cmd, req);
}

/** A fault the bridge raises itself (never sent by the backend). */
export function bridgeFault(
  code: ApiErrorCode,
  message: string,
  details?: Record<string, unknown>,
) {
  const error: ApiError = details === undefined ? { code, message } : { code, message, details };
  return new ApiFault(error);
}

/** A field the bridge cannot translate (unknown reference name, unsupported value). */
export function fieldFault(field: string, message: string): ApiFault {
  return bridgeFault('VALIDATION', message, { field });
}

/** A UI command the bridge does not translate (`reason` says why). Clean rejection; never a silent send. */
export function notImplemented(cmd: string, reason?: string): ApiFault {
  const message =
    reason ??
    `The bridge does not translate "${cmd}" yet: it is not wired to the backend in this build.`;
  return bridgeFault('NOT_IMPLEMENTED', message, { command: cmd });
}
