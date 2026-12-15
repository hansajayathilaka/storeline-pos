import { ApiFault, isApiError, type TokenTransport } from './transport';
import type { ApiError, CommandName } from './types';

/**
 * The HTTP transport (backend plan §7): `fetch('/api/<command>')` with a bearer
 * token and a JSON body. A non-2xx response body is the contract `ApiError`
 * shape and is re-thrown as an `ApiFault` so screens see one error type over
 * HTTP, Tauri and the mock.
 */
export class HttpTransport implements TokenTransport {
  private token: string | null = null;

  constructor(private readonly baseUrl = '') {}

  setToken(token: string | null): void {
    this.token = token;
  }

  async call<Req, Res>(cmd: CommandName, req: Req): Promise<Res> {
    const headers: Record<string, string> = { 'content-type': 'application/json' };
    if (this.token) headers.authorization = `Bearer ${this.token}`;

    const response = await fetch(`${this.baseUrl}/api/${cmd}`, {
      method: 'POST',
      headers,
      body: JSON.stringify(req),
    });

    if (response.ok) {
      return (await response.json()) as Res;
    }

    throw await toFault(response);
  }
}

/** Turn a non-2xx response into an `ApiFault`, falling back to `INTERNAL`. */
async function toFault(response: Response): Promise<ApiFault> {
  let body: unknown;
  try {
    body = await response.json();
  } catch {
    body = null;
  }
  if (isApiError(body)) {
    return new ApiFault(body);
  }
  const apiError: ApiError = {
    code: 'INTERNAL',
    message: `The server returned an unexpected error (HTTP ${response.status}).`,
  };
  return new ApiFault(apiError);
}
