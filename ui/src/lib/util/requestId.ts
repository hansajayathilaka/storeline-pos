/** One id per create attempt (`client_request_id`, CLAUDE.md rule 9). Keep it for every retry. */
export function newRequestId(): string {
  const c = globalThis.crypto as Crypto | undefined;
  if (c && typeof c.randomUUID === 'function') return c.randomUUID();
  return `r-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
}

/**
 * Request ids for the writes of one screen. A retry of the same request keeps its id until an answer
 * says it worked, so a lost answer cannot post twice. After a success, or when the request changed, the
 * next try gets a new id: the backend would otherwise give back the first result and drop the change.
 */
export class RequestIds {
  private readonly open = new Map<string, { id: string; key: string }>();

  constructor(private readonly newId: () => string = newRequestId) {}

  /** Sends `body` for `slot` (what the user is doing, with its target if there can be several). */
  async send<R>(slot: string, body: unknown, call: (id: string) => Promise<R>): Promise<R> {
    const id = this.idFor(slot, body);
    const res = await call(id);
    if (this.open.get(slot)?.id === id) this.open.delete(slot);
    return res;
  }

  /** The id without closing it: for a write that is only finished by a later step (`done`). */
  idFor(slot: string, body: unknown): string {
    const key = JSON.stringify(body);
    const last = this.open.get(slot);
    if (last?.key === key) return last.id;
    const id = this.newId();
    this.open.set(slot, { id, key });
    return id;
  }

  /** The write worked, or the user started over. */
  done(slot: string): void {
    this.open.delete(slot);
  }
}
