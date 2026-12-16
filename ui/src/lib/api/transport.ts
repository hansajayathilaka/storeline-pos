import type { ApiError, ApiErrorCode } from './types';

/**
 * Architecture §5: one call shape for every transport. `cmd` is a command name: a UI
 * `CommandName` for the mock and the direct transports, or any backend command name
 * when the bridge (./bridge) sends a request to the real backend. The string type is
 * deliberate; the typed surface is `api` in ./client.
 */
export interface Transport {
  call<Req, Res>(cmd: string, req: Req): Promise<Res>;
}

/** Transports that carry a bearer token (HttpTransport, MockTransport). Tauri keeps the session in Rust. */
export interface TokenTransport extends Transport {
  setToken(token: string | null): void;
}

export function isTokenTransport(t: Transport): t is TokenTransport {
  return typeof (t as Partial<TokenTransport>).setToken === 'function';
}

/**
 * The in-memory prototype backend (MockTransport). Only this transport answers the
 * prototype-only `proto_*` commands. Tauri and HTTP never see them: the contract has
 * no handler for them, so a call would fail.
 */
export interface PrototypeTransport extends Transport {
  readonly isPrototype: true;
}

export function isPrototypeTransport(t: Transport): t is PrototypeTransport {
  return (t as Partial<PrototypeTransport>).isPrototype === true;
}

/** Rejection value of Transport.call. Carries the backend ApiError. */
export class ApiFault extends Error implements ApiError {
  readonly code: ApiErrorCode;
  readonly details?: Record<string, unknown>;

  constructor(error: ApiError) {
    super(error.message);
    this.name = 'ApiFault';
    this.code = error.code;
    this.details = error.details;
  }
}

export function isApiError(e: unknown): e is ApiError {
  return (
    typeof e === 'object' &&
    e !== null &&
    typeof (e as ApiError).code === 'string' &&
    typeof (e as ApiError).message === 'string'
  );
}
