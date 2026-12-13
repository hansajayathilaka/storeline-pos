import { t } from '../i18n';
import { resolveScreen } from './registry';
import { tabs } from './tabs.svelte';
import { toasts } from './toasts.svelte';
import { focusScreen, ui } from './ui.svelte';

/** Open (or focus) a screen tab. At the 12-tab limit it offers to close the oldest clean tab (plan §3). */
export async function openScreen(
  screen: string,
  params: Record<string, unknown> = {},
  title?: string,
): Promise<void> {
  ui.closeAll();
  const result = tabs.open(screen, params, title);
  if (!result.ok) {
    if (result.closableId === null) {
      toasts.show(t('tabs.limitNoneClosable'), 'warning');
      return;
    }
    const yes = await ui.confirm(t('tabs.limitTitle'), t('tabs.limitMessage'), true);
    if (!yes) return;
    tabs.close(result.closableId);
    tabs.open(screen, params, title);
  }
  // Wait for the new screen to mount, then move focus into it.
  queueMicrotask(() => requestAnimationFrame(focusScreen));
}

/** Esc on a tab: closes a clean tab, asks before closing a dirty document (PA-04). */
export async function closeActiveTab(): Promise<void> {
  const tab = tabs.active;
  if (!tab) return;
  if (tab.dirty) {
    const yes = await ui.confirm(t('tabs.parkTitle'), t('tabs.parkMessage'), true);
    if (!yes) return;
    await resolveScreen(tab.screen).park?.(tab);
  }
  tabs.close(tab.id);
  queueMicrotask(() => requestAnimationFrame(focusScreen));
}
