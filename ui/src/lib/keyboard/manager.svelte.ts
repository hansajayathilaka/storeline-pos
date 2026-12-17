import { untrack } from 'svelte';
import {
  BROWSER_GUARDED,
  canonicalKey,
  formatKey,
  isNavKey,
  isTextKey,
  normalizeEvent,
} from './keys';

/** global < screen < grid < dialog; the innermost active scope wins (plan §5). */
export type Scope = 'global' | 'screen' | 'grid' | 'dialog';
const RANK: Record<Scope, number> = { global: 0, screen: 1, grid: 2, dialog: 3 };

export interface BindingSpec {
  /** One or more keys, e.g. `['ctrl+tab', 'alt+.']` for a browser-safe fallback. */
  keys: string | string[];
  /** Return `false` to say "not handled" and let lower scopes try. */
  handler: (e: KeyboardEvent) => boolean | void;
  /** i18n key shown in the status-bar legend. */
  legend?: string;
  /** i18n key shown in the F1 help overlay (defaults to `legend`). */
  help?: string;
  /** Text to show instead of the first key, e.g. `↑↓`. */
  display?: string;
  /** Run even when a text field has focus and the key is a navigation key (Enter, arrows…). */
  allowInInput?: boolean;
  /** Global bindings only: keep working while a modal dialog is open. */
  allowInModal?: boolean;
  when?: () => boolean;
}

interface Registered extends BindingSpec {
  keyList: string[];
  scope: Scope;
  owner: string;
  seq: number;
}

interface Layer {
  scope: Exclude<Scope, 'global'>;
  owner: string;
  modal: boolean;
  seq: number;
}

export interface LegendItem {
  keys: string;
  label: string;
  scope: Scope;
}

export interface MountOptions {
  modal?: boolean;
}

export class KeyboardManager {
  private layers = $state.raw<Layer[]>([]);
  private bindings = $state.raw<Registered[]>([]);
  private seq = 0;
  private target: EventTarget | null = null;
  private listener = (e: Event): void => {
    this.handle(e as KeyboardEvent);
  };

  /**
   * Activate a scope and register its bindings. Returns a disposer; call it when the screen or dialog goes away.
   * `global` bindings are always active; others are active only while mounted.
   * Safe to call inside `$effect`: it writes the layer lists but never subscribes to them.
   */
  mount(scope: Scope, specs: BindingSpec[], opts: MountOptions = {}): () => void {
    const owner = `o${++this.seq}`;
    // An empty layer (a screen mounting `dialog` with no dialog open) must not register: a modal layer
    // cuts off the screen and grid keys below it, so it would silently disable the screen's shortcuts.
    if (scope !== 'global' && specs.length > 0) {
      this.layers = [
        ...untrack(() => this.layers),
        { scope, owner, modal: opts.modal ?? scope === 'dialog', seq: this.seq },
      ];
    }
    const regs = specs.map<Registered>((s) => ({
      ...s,
      keyList: (Array.isArray(s.keys) ? s.keys : [s.keys]).map(canonicalKey),
      scope,
      owner,
      seq: ++this.seq,
    }));
    this.bindings = [...untrack(() => this.bindings), ...regs];
    return () => {
      this.layers = untrack(() => this.layers).filter((l) => l.owner !== owner);
      this.bindings = untrack(() => this.bindings).filter((b) => b.owner !== owner);
    };
  }

  /** Layers from innermost to outermost; a modal layer cuts off everything below it except global `allowInModal`. */
  private ordered(): { layer: Layer | null; modalCut: boolean }[] {
    const sorted = [...this.layers].sort((a, b) => RANK[b.scope] - RANK[a.scope] || b.seq - a.seq);
    const out: { layer: Layer | null; modalCut: boolean }[] = [];
    let cut = false;
    for (const layer of sorted) {
      if (cut) break;
      out.push({ layer, modalCut: false });
      if (layer.modal) cut = true;
    }
    out.push({ layer: null, modalCut: cut });
    return out;
  }

  private candidates(layer: Layer | null, modalCut: boolean): Registered[] {
    const list = layer
      ? this.bindings.filter((b) => b.owner === layer.owner)
      : this.bindings.filter((b) => b.scope === 'global' && (!modalCut || b.allowInModal));
    return list.filter((b) => !b.when || b.when()).sort((a, b) => b.seq - a.seq);
  }

  /** Dispatch a keydown. Returns true when a binding handled it. */
  handle(e: KeyboardEvent): boolean {
    if (e.defaultPrevented || e.isComposing) return false;
    const norm = normalizeEvent(e);
    const editable = isEditable(e.target);
    if (editable && isTextKey(norm)) return false;
    const navInInput = editable && isNavKey(norm);

    for (const { layer, modalCut } of this.ordered()) {
      for (const b of this.candidates(layer, modalCut)) {
        if (!b.keyList.includes(norm)) continue;
        if (navInInput && !b.allowInInput) continue;
        if (b.handler(e) === false) continue;
        e.preventDefault();
        return true;
      }
    }
    if (BROWSER_GUARDED.has(norm)) e.preventDefault();
    return false;
  }

  /** Legend for the status bar: innermost scope first, deduplicated by key. */
  legend(max = 8): LegendItem[] {
    return this.collect((b) => b.legend, max);
  }

  /** Everything for the F1 overlay (legend and help-only entries of every active scope). */
  help(): LegendItem[] {
    return this.collect((b) => b.help ?? b.legend, Infinity);
  }

  private collect(label: (b: Registered) => string | undefined, max: number): LegendItem[] {
    const seen = new Set<string>();
    const out: LegendItem[] = [];
    for (const { layer, modalCut } of this.ordered()) {
      for (const b of this.candidates(layer, modalCut).reverse()) {
        const text = label(b);
        if (!text) continue;
        const first = b.keyList[0] ?? '';
        // An inner binding on the same key shadows the outer one, so show only the first.
        if (seen.has(first)) continue;
        seen.add(first);
        out.push({ keys: b.display ?? formatKey(first), label: text, scope: b.scope });
      }
    }
    return out.slice(0, max);
  }

  attach(target: EventTarget): () => void {
    this.detach();
    target.addEventListener('keydown', this.listener);
    this.target = target;
    return () => this.detach();
  }

  private detach(): void {
    this.target?.removeEventListener('keydown', this.listener);
    this.target = null;
  }

  /** Test helper. */
  clear(): void {
    this.layers = [];
    this.bindings = [];
  }
}

function isEditable(t: EventTarget | null): boolean {
  if (!(t instanceof HTMLElement)) return false;
  if (t.isContentEditable) return true;
  if (t instanceof HTMLTextAreaElement || t instanceof HTMLSelectElement) return true;
  if (t instanceof HTMLInputElement) {
    return !['button', 'checkbox', 'radio', 'submit', 'reset', 'range', 'file', 'color'].includes(
      t.type,
    );
  }
  return false;
}

export const keys = new KeyboardManager();
