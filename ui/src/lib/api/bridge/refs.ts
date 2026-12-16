// Reference data (makes, categories, vehicle models, units, banks) for name → id translation.
// The UI sends names (`category: "Brakes"`); the backend takes ids. One `refdata_list` call per
// kind, cached until the session changes (login, logout). Failed loads are not cached.
import type { RefEntry } from '../generated/RefEntry';
import type { RefKind } from '../generated/RefKind';
import type { Transport } from '../transport';
import { send } from './backend';

export class RefCache {
  private readonly loads = new Map<RefKind, Promise<RefEntry[]>>();

  constructor(private readonly backend: Transport) {}

  /** Every entry of a kind, including inactive ones (the caller decides what to show). */
  entries(kind: RefKind): Promise<RefEntry[]> {
    const cached = this.loads.get(kind);
    if (cached) return cached;
    const load = send(this.backend, 'refdata_list', { kind, include_inactive: true }).then(
      (res) => res.entries,
    );
    this.loads.set(kind, load);
    load.catch(() => this.loads.delete(kind));
    return load;
  }

  /** Drop every cached list (called on login and logout). */
  clear(): void {
    this.loads.clear();
  }
}

/** The active entry with this name, or undefined. Names are compared exactly, as the UI sends them. */
export function activeByName(entries: RefEntry[], name: string): RefEntry | undefined {
  return entries.find((e) => e.is_active && e.name === name);
}

/** Any entry (active or not) with this name. Used for filters, where an inactive value still matches. */
export function anyByName(entries: RefEntry[], name: string): RefEntry | undefined {
  return entries.find((e) => e.name === name);
}
