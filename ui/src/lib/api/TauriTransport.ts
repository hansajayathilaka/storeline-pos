import { invoke } from '@tauri-apps/api/core';
import { ApiFault, isApiError, type Transport } from './transport';
import type { ApiError, CommandName } from './types';

/**
 * The Tauri transport (tech-stack §5, backend plan slice 8): `invoke('<command>', { req })`
 * reaches the `#[tauri::command]` of the same name in `sl-adapter-tauri`, which runs the
 * same `sl-app` method as the HTTP route.
 *
 * The session lives in Rust, so this transport has no token and no `setToken`. A rejected
 * `invoke` carries the backend `ApiError` as its value; it is re-thrown as an `ApiFault`
 * so screens see one error type over Tauri, HTTP and the mock.
 */
export class TauriTransport implements Transport {
  async call<Req, Res>(cmd: CommandName, req: Req): Promise<Res> {
    try {
      return await invoke<Res>(cmd, { req });
    } catch (e) {
      throw toFault(e);
    }
  }
}

/**
 * Map a rejection from `invoke` to an `ApiFault`. A non-`ApiError` rejection means
 * the call never reached a command (Tauri could not find it or decode its arguments),
 * so it is reported as `INTERNAL` with a message that does not leak the raw text.
 */
export function toFault(e: unknown): ApiFault {
  if (isApiError(e)) return new ApiFault(e);
  const apiError: ApiError = {
    code: 'INTERNAL',
    message: 'The desktop app could not complete this request. Please try again.',
  };
  return new ApiFault(apiError);
}
