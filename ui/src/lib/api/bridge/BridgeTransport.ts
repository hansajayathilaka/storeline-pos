// The bridge: a `Transport` that answers UI commands by calling the real backend (sl-contract)
// through the wrapped transport. Screens never see the difference; the bridge translates names,
// units and shapes (./routes, ./translate-*). The wrapped transport is `HttpTransport` (web) or
// `TauriTransport` (desktop).
import {
  ApiFault,
  isApiError,
  isTokenTransport,
  type TokenTransport,
  type Transport,
} from '../transport';
import { RequestIds } from '../../util/requestId';
import { RefCache } from './refs';
import { bridgeFault, notImplemented } from './backend';
import { MAPPED, unmappedReason, type BridgeContext } from './routes';

/** A new request id for create commands (`client_request_id`, CLAUDE.md rule 9). */
export function newRequestId(): string {
  return globalThis.crypto.randomUUID();
}

export class BridgeTransport implements Transport {
  protected readonly ctx: BridgeContext;

  constructor(backend: Transport, newId: () => string = newRequestId) {
    this.ctx = { backend, refs: new RefCache(backend), newId, ids: new RequestIds(newId) };
  }

  async call<Req, Res>(cmd: string, req: Req): Promise<Res> {
    if (!Object.hasOwn(MAPPED, cmd)) {
      throw notImplemented(cmd, unmappedReason(cmd));
    }
    const route = MAPPED[cmd as keyof typeof MAPPED] as unknown as (
      ctx: BridgeContext,
      req: Req,
    ) => Promise<Res>;
    try {
      return await route(this.ctx, req);
    } catch (e) {
      throw toBridgeFault(e);
    }
  }
}

/**
 * The bridge over HTTP. It keeps the bearer token (`setToken`) on the wrapped `HttpTransport`,
 * so `api.holdsSessionToken()` stays true and session restore sends the saved token.
 */
export class HttpBridgeTransport extends BridgeTransport implements TokenTransport {
  private readonly tokenBackend: TokenTransport;

  constructor(backend: Transport, newId?: () => string) {
    super(backend, newId);
    if (!isTokenTransport(backend)) {
      throw new Error('HttpBridgeTransport needs a token-carrying backend transport');
    }
    this.tokenBackend = backend;
  }

  setToken(token: string | null): void {
    this.tokenBackend.setToken(token);
    // A new or cleared session may see other reference data; drop the cached lists.
    this.ctx.refs.clear();
  }
}

/** Rejections the bridge did not raise itself (a backend shape it cannot read) become INTERNAL. */
export function toBridgeFault(e: unknown): ApiFault {
  if (e instanceof ApiFault) return e;
  if (isApiError(e)) return new ApiFault(e);
  return bridgeFault('INTERNAL', 'The app could not read the server response. Please try again.');
}
