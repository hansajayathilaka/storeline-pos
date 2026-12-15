import type { DemoControls, DemoState } from '../demo';
import { ApiFault, type PrototypeTransport, type TokenTransport } from '../transport';
import { COMMAND_NAMES, type CommandName, type ImplementedCommand } from '../types';
import { alignToToday, buildSeed, SEED_VERSION, type DbState } from './db';
import type { Ctx, Handler } from './handlers/context';
import { handlers } from './handlers';
import { isWrite, latencyMs } from './latency';
import { clearSnapshots, dropOldSnapshots, loadSnapshot, saveSnapshot } from './persistence';

const DEMO_KEY = 'storeline-proto:demo';
const PERSISTING = new Set<CommandName>(['auth_login', 'auth_logout', 'auth_approve']);

export interface MockOptions {
  /** `zero` removes all waiting; used by tests. */
  latency?: DemoState['latency'];
  persist?: boolean;
  now?: () => number;
  today?: string;
}

function loadDemoState(): Pick<DemoState, 'latency' | 'printerOffline'> {
  try {
    const raw = localStorage.getItem(DEMO_KEY);
    if (raw) return JSON.parse(raw) as Pick<DemoState, 'latency' | 'printerOffline'>;
  } catch {
    // fall through
  }
  return { latency: 'normal', printerOffline: false };
}

/** In-memory backend for the UI-first prototype (plan §7). Same shape as the future Tauri/HTTP transports. */
export class MockTransport implements TokenTransport, DemoControls, PrototypeTransport {
  /** Marks the prototype backend: only it may be sent the `proto_*` helpers. */
  readonly isPrototype = true as const;
  private db: DbState;
  private token: string | null = null;
  private demo: DemoState;
  private listeners = new Set<(s: DemoState) => void>();
  private readonly persist: boolean;
  private readonly now: () => number;

  constructor(opts: MockOptions = {}) {
    this.persist = opts.persist ?? true;
    this.now = opts.now ?? Date.now;
    const base = this.persist
      ? loadDemoState()
      : { latency: 'normal' as const, printerOffline: false };
    this.demo = {
      latency: opts.latency ?? base.latency,
      printerOffline: base.printerOffline,
      seedVersion: SEED_VERSION,
    };
    if (this.persist) dropOldSnapshots();
    const saved = this.persist ? loadSnapshot() : null;
    if (saved) {
      alignToToday(saved, opts.today);
      this.db = saved;
    } else {
      this.db = buildSeed(opts.today);
      if (this.persist) saveSnapshot(this.db);
    }
  }

  setToken(token: string | null): void {
    this.token = token;
  }

  async call<Req, Res>(cmd: CommandName, req: Req): Promise<Res> {
    const wait = latencyMs(cmd, this.demo.latency);
    if (wait > 0) await new Promise((r) => setTimeout(r, wait));

    if (!(COMMAND_NAMES as readonly string[]).includes(cmd)) {
      throw new ApiFault({ code: 'NOT_FOUND', message: `Unknown command ${String(cmd)}.` });
    }
    const handler = (handlers as Record<string, Handler<ImplementedCommand> | undefined>)[cmd];
    if (!handler) {
      throw new ApiFault({
        code: 'NOT_FOUND',
        message: 'This function is not part of the prototype yet.',
        details: { command: cmd },
      });
    }

    const session = this.token ? this.db.sessions.find((s) => s.token === this.token) : undefined;
    const user = session
      ? (this.db.users.find((u) => u.id === session.user_id && u.is_active) ?? null)
      : null;
    const permissions = user
      ? (this.db.roles.find((r) => r.code === user.role_code)?.permissions ?? [])
      : [];
    const ctx: Ctx = { db: this.db, user, permissions, token: this.token, now: this.now };

    // Clone in and out so callers can never mutate the database by holding a reference.
    // Requests may be Svelte $state proxies; structuredClone cannot clone proxies, so use
    // a JSON round-trip (DTOs are JSON-safe by design).
    const input = JSON.parse(JSON.stringify(req)) as never;
    const out = handler(ctx, input);
    if (isWrite(cmd) || PERSISTING.has(cmd)) this.save();
    return JSON.parse(JSON.stringify(out)) as Res;
  }

  private save(): void {
    if (this.persist) saveSnapshot(this.db);
  }

  // DemoControls
  getState(): DemoState {
    return { ...this.demo };
  }

  setState(patch: Partial<Omit<DemoState, 'seedVersion'>>): void {
    this.demo = { ...this.demo, ...patch };
    if (this.persist) {
      try {
        localStorage.setItem(
          DEMO_KEY,
          JSON.stringify({ latency: this.demo.latency, printerOffline: this.demo.printerOffline }),
        );
      } catch {
        // ignore
      }
    }
    this.listeners.forEach((cb) => cb({ ...this.demo }));
  }

  reset(): void {
    if (this.persist) clearSnapshots();
    this.db = buildSeed();
    this.token = null;
    this.save();
  }

  onChange(cb: (s: DemoState) => void): () => void {
    this.listeners.add(cb);
    return () => this.listeners.delete(cb);
  }
}
