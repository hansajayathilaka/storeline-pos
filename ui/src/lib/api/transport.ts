import type { ApiError, ApiErrorCode, CommandName } from './types';

/** Architecture §5. TauriTransport and HttpTransport implement the same shape later. */
export interface Transport {
  call<Req, Res>(cmd: CommandName, req: Req): Promise<Res>;
}

/** Transports that carry a bearer token (HttpTransport, MockTransport). Tauri keeps the session in Rust. */
export interface TokenTransport extends Transport {
  setToken(token: string | null): void;
}

export function isTokenTransport(t: Transport): t is TokenTransport {
  return typeof (t as Partial<TokenTransport>).setToken === 'function';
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
