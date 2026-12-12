import type { Component } from 'svelte';
import { describeScreen } from './menu';
import type { Tab } from './tabs.svelte';

/** A screen is registered once; the shell never needs to know about it beyond this record. */
export interface ScreenProps {
  tab: Tab;
}

export interface ScreenDef {
  id: string;
  titleKey: string;
  load: () => Promise<{ default: Component<ScreenProps> }>;
  /** Several tabs of this screen may be open (one per document). */
  multiInstance?: boolean;
  /** Defaults to true; the dashboard is pinned. */
  closable?: boolean;
  /** Documents are hidden from other users on quick switch (F01-FR-006). */
  document?: boolean;
  /** Counter screens use the 17 px base font and the collapsed menu rail. */
  counter?: boolean;
  /** Called when the user answers Y to "Park this draft?" (PA-04). */
  park?: (tab: Tab) => Promise<void>;
}

const screens = new Map<string, ScreenDef>();

export function registerScreen(def: ScreenDef): void {
  screens.set(def.id, def);
}

export function registerScreens(defs: ScreenDef[]): void {
  defs.forEach(registerScreen);
}

export function isRegistered(id: string): boolean {
  return screens.has(id);
}

/** Registered definition, or the "coming in a later prototype slice" fallback for menu entries without a screen yet. */
export function resolveScreen(id: string): ScreenDef {
  const def = screens.get(id);
  if (def) return def;
  const info = describeScreen(id);
  return {
    id,
    titleKey: info.titleKey,
    load: () => import('../../screens/common/ComingSoonScreen.svelte'),
    multiInstance: info.multiInstance,
  };
}
