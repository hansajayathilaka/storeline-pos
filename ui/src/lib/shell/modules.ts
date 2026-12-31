import { session } from '../session/session.svelte';
import type { MenuEntry, ShopModule } from './menu';

/** False only when the shop has switched the module off in Settings. No module means always on. */
export function moduleOn(module?: ShopModule): boolean {
  return module === undefined || session.setting<boolean>(`modules.${module}`, true);
}

/** A menu entry the session may see: its permission is held and its module is on. */
export function entryVisible(entry: MenuEntry): boolean {
  return session.can(entry.permission) && moduleOn(entry.module);
}
