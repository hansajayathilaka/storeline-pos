import { demoControls, prototypeTools } from '../api/client';
import { t } from '../i18n';
import { session } from '../session/session.svelte';
import { theme } from '../theme/theme.svelte';
import { MODULES, DASHBOARD_SCREEN } from './menu';
import { entryVisible } from './modules';
import { openScreen } from './navigation';
import type { PaletteEntry } from './palette';
import { toasts } from './toasts.svelte';
import { ui } from './ui.svelte';

/** The prototype tools (demo panel, demo reset, feedback). Set by VITE_PROTOTYPE in api/runtime. */
export const PROTOTYPE_TOOLS = prototypeTools;

export async function resetDemoData(): Promise<void> {
  const yes = await ui.confirm(t('demo.resetTitle'), t('demo.resetMessage'), false);
  if (!yes) return;
  demoControls?.reset();
  localStorage.removeItem('storeline-proto:session');
  localStorage.removeItem('storeline-proto:tabs');
  location.reload();
}

export function lockNow(): void {
  ui.closeAll();
  session.lock();
}

export function openModuleOrExplain(moduleId: string): void {
  const mod = MODULES.find((m) => m.id === moduleId);
  if (!mod || !session.can(mod.permission)) return;
  if (mod.disabled) {
    toasts.show(t('menu.accountsLater'), 'info');
    return;
  }
  ui.palette = false;
  ui.openModule = mod.id;
}

/** Screens the session may open, plus actions. Documents and items are added by the palette itself. */
export function buildPaletteEntries(): PaletteEntry[] {
  const out: PaletteEntry[] = [
    {
      id: 'screen:dashboard',
      label: t('screen.dashboard'),
      keywords: ['home', 'overview'],
      kind: 'screen',
      run: () => void openScreen(DASHBOARD_SCREEN),
    },
  ];
  for (const mod of MODULES) {
    if (!session.can(mod.permission) || mod.disabled) continue;
    for (const e of mod.entries) {
      if (!entryVisible(e)) continue;
      out.push({
        id: `screen:${e.screen}`,
        label: t(e.titleKey),
        keywords: e.keywords ?? [],
        kind: 'screen',
        shortcut: e.shortcut,
        hint: t(mod.labelKey),
        run: () => void openScreen(e.screen),
      });
    }
  }
  const action = (
    id: string,
    labelKey: string,
    run: () => void,
    shortcut?: string,
    keywords: string[] = [],
  ): void => {
    out.push({ id: `action:${id}`, label: t(labelKey), keywords, kind: 'action', shortcut, run });
  };
  action('lock', 'action.lock', lockNow, 'Ctrl+L', ['switch user', 'pin']);
  action('theme', 'action.toggleTheme', () => theme.toggle(), undefined, ['dark', 'light', 'mode']);
  action(
    'help',
    'action.help',
    () => {
      ui.closeAll();
      ui.help = true;
    },
    'F1',
    ['keys', 'shortcuts'],
  );
  action(
    'calc',
    'action.calculator',
    () => {
      ui.closeAll();
      ui.calculator = true;
    },
    'F9',
  );
  action(
    'menu',
    'action.toggleMenu',
    () => {
      ui.closeAll();
      ui.menuCollapsed = !ui.menuCollapsed;
    },
    'Ctrl+B',
    ['sidebar', 'collapse'],
  );
  action(
    'secret',
    'action.changeSecret',
    () => {
      ui.closeAll();
      ui.changeSecret = true;
    },
    undefined,
    ['password', 'pin', 'change'],
  );
  action(
    'logout',
    'action.logout',
    () => {
      ui.closeAll();
      void session.logout();
    },
    undefined,
    ['sign out', 'log out', 'exit'],
  );
  if (PROTOTYPE_TOOLS) {
    action('reset', 'action.resetDemo', () => void resetDemoData(), undefined, [
      'demo',
      'seed',
      'clear',
    ]);
    action(
      'demo',
      'action.demoPanel',
      () => {
        ui.closeAll();
        ui.demoPanel = true;
      },
      'Ctrl+Shift+D',
      ['latency', 'printer'],
    );
    action(
      'feedback',
      'action.feedback',
      () => {
        ui.closeAll();
        ui.feedback = true;
      },
      'Ctrl+Shift+F',
      ['note', 'comment'],
    );
  }
  return out;
}
