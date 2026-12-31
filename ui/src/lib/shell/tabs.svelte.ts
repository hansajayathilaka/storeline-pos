import { resolveScreen } from './registry';
import { DASHBOARD_SCREEN } from './menu';
import { t } from '../i18n';

export const MAX_TABS = 12;
const KEY = 'storeline-proto:tabs';

export interface Tab {
  id: string;
  screen: string;
  params: Record<string, unknown>;
  title: string;
  /** The screen's runes state object; kept here so drafts survive tab switches. */
  state: Record<string, unknown>;
  dirty: boolean;
  ownerUserId: number;
}

export type OpenResult =
  { ok: true; tab: Tab } | { ok: false; reason: 'limit'; closableId: string | null };

interface Saved {
  tabs: Tab[];
  active: Record<string, string>;
}

function uid(): string {
  return `tab-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e6).toString(36)}`;
}

/** Tab model (plan §3). Every tab belongs to the user who opened it; other users never see it. */
class TabsStore {
  all = $state<Tab[]>([]);
  private activeByUser = $state<Record<string, string>>({});
  userId = $state<number | null>(null);

  constructor() {
    this.load();
  }

  get visible(): Tab[] {
    return this.all.filter((x) => x.ownerUserId === this.userId);
  }

  get active(): Tab | undefined {
    const list = this.visible;
    const id = this.userId === null ? undefined : this.activeByUser[String(this.userId)];
    return list.find((x) => x.id === id) ?? list[0];
  }

  private load(): void {
    try {
      const raw = localStorage.getItem(KEY);
      if (!raw) return;
      const saved = JSON.parse(raw) as Saved;
      this.all = saved.tabs;
      this.activeByUser = saved.active;
    } catch {
      // A damaged snapshot only costs the saved layout.
    }
  }

  persist(): void {
    try {
      const saved: Saved = {
        tabs: $state.snapshot(this.all) as Tab[],
        active: { ...this.activeByUser },
      };
      localStorage.setItem(KEY, JSON.stringify(saved));
    } catch {
      // ignore quota errors
    }
  }

  /** Switch the visible set to this user (login, quick switch, logout with null) and make sure Home exists. */
  setUser(userId: number | null): void {
    this.userId = userId;
    if (userId !== null) this.ensureHome(userId);
  }

  private ensureHome(userId: number): void {
    if (!this.all.some((x) => x.ownerUserId === userId && x.screen === DASHBOARD_SCREEN)) {
      const home: Tab = {
        id: uid(),
        screen: DASHBOARD_SCREEN,
        params: {},
        title: t(resolveScreen(DASHBOARD_SCREEN).titleKey),
        state: {},
        dirty: false,
        ownerUserId: userId,
      };
      this.all = [home, ...this.all];
      this.activeByUser[String(userId)] ??= home.id;
    }
    this.persist();
  }

  open(screen: string, params: Record<string, unknown> = {}, title?: string): OpenResult {
    if (this.userId === null) return { ok: false, reason: 'limit', closableId: null };
    const def = resolveScreen(screen);
    const mine = this.visible;

    const existing = mine.find((x) => {
      if (x.screen !== screen) return false;
      if (!def.multiInstance) return true;
      return params.id !== undefined && x.params.id === params.id;
    });
    if (existing) {
      this.activate(existing.id);
      return { ok: true, tab: existing };
    }
    if (mine.length >= MAX_TABS) {
      const oldestClean = mine.find((x) => !x.dirty && resolveScreen(x.screen).closable !== false);
      return { ok: false, reason: 'limit', closableId: oldestClean?.id ?? null };
    }
    const tab: Tab = {
      id: uid(),
      screen,
      params,
      title: title ?? t(def.titleKey),
      state: {},
      dirty: false,
      ownerUserId: this.userId,
    };
    this.all = [...this.all, tab];
    this.activate(tab.id);
    return { ok: true, tab };
  }

  activate(id: string): void {
    if (this.userId === null) return;
    if (!this.visible.some((x) => x.id === id)) return;
    this.activeByUser[String(this.userId)] = id;
    this.persist();
  }

  close(id: string): void {
    const list = this.visible;
    const idx = list.findIndex((x) => x.id === id);
    const tab = list[idx];
    if (!tab || resolveScreen(tab.screen).closable === false) return;
    const wasActive = this.active?.id === id;
    this.all = this.all.filter((x) => x.id !== id);
    if (wasActive) {
      const next = this.visible[Math.min(idx, this.visible.length - 1)];
      if (next) this.activate(next.id);
    }
    this.persist();
  }

  /** Ctrl+Tab (delta 1) and Ctrl+Shift+Tab (delta -1). */
  cycle(delta: 1 | -1): void {
    const list = this.visible;
    if (list.length < 2) return;
    const i = list.findIndex((x) => x.id === this.active?.id);
    const next = list[(i + delta + list.length) % list.length];
    if (next) this.activate(next.id);
  }

  /** Alt+1…9, 1-based. */
  goto(n: number): void {
    const tab = this.visible[n - 1];
    if (tab) this.activate(tab.id);
  }

  setDirty(id: string, dirty: boolean): void {
    const tab = this.all.find((x) => x.id === id);
    if (tab) tab.dirty = dirty;
    this.persist();
  }

  setTitle(id: string, title: string): void {
    const tab = this.all.find((x) => x.id === id);
    if (tab) tab.title = title;
    this.persist();
  }

  /** Name the document a tab holds, so opening the same document again finds this tab. */
  setDocument(id: string, documentId: string): void {
    const tab = this.all.find((x) => x.id === id);
    if (tab) tab.params.id = documentId;
    this.persist();
  }

  /** Test helper. */
  reset(): void {
    this.all = [];
    this.activeByUser = {};
    this.userId = null;
  }
}

export const tabs = new TabsStore();
