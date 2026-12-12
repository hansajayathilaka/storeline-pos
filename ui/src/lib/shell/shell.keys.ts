import { t } from '../i18n';
import type { BindingSpec } from '../keyboard/manager.svelte';
import { keys } from '../keyboard/manager.svelte';
import { session } from '../session/session.svelte';
import { MODULES } from './menu';
import { PROTOTYPE_TOOLS, lockNow, openModuleOrExplain } from './actions';
import { closeActiveTab, openScreen } from './navigation';
import { tabs } from './tabs.svelte';
import { toasts } from './toasts.svelte';
import { focusScreen, ui } from './ui.svelte';

function focusInField(): boolean {
  const el = document.activeElement;
  return (
    el instanceof HTMLInputElement ||
    el instanceof HTMLTextAreaElement ||
    el instanceof HTMLSelectElement
  );
}

/** Global scope (ui-guidelines §2, plan §5). Screens add their own bindings in the screen/grid scopes. */
export function shellBindings(): BindingSpec[] {
  const list: BindingSpec[] = [
    {
      keys: 'f1',
      legend: 'legend.help',
      handler: () => {
        ui.helpItems = keys.help();
        ui.help = true;
      },
    },
    { keys: 'ctrl+k', legend: 'legend.palette', handler: () => void (ui.palette = true) },
    {
      keys: 'f2',
      legend: 'legend.newInvoice',
      when: () => session.can('sales.invoice.create'),
      handler: () => void openScreen('sales.invoice.new'),
    },
    {
      keys: 'ctrl+l',
      legend: 'legend.lock',
      allowInModal: true,
      when: () => !session.locked,
      handler: () => lockNow(),
    },
    {
      keys: 'f9',
      legend: 'legend.calculator',
      allowInModal: true,
      when: () => !session.locked && !ui.calculator,
      handler: () => {
        ui.calcReturnTo =
          document.activeElement instanceof HTMLElement ? document.activeElement : null;
        ui.calculator = true;
      },
    },
    {
      keys: 'escape',
      legend: 'legend.closeTab',
      when: () => (tabs.active ? tabs.active.screen !== 'dashboard' : false),
      handler: () => {
        // Esc inside a field only leaves the field; a second Esc closes the tab.
        if (focusInField()) focusScreen();
        else void closeActiveTab();
      },
    },
    { keys: ['ctrl+tab', 'alt+.'], help: 'legend.nextTab', handler: () => tabs.cycle(1) },
    { keys: ['ctrl+shift+tab', 'alt+,'], help: 'legend.prevTab', handler: () => tabs.cycle(-1) },
    {
      keys: Array.from({ length: 9 }, (_, i) => `alt+${i + 1}`),
      help: 'legend.gotoTab',
      display: 'Alt+1…9',
      handler: (e) => {
        const n = Number(e.code.replace('Digit', ''));
        tabs.goto(n);
        queueMicrotask(focusScreen);
      },
    },
    {
      keys: 'ctrl+b',
      help: 'legend.toggleMenu',
      handler: () => void (ui.menuCollapsed = !ui.menuCollapsed),
    },
  ];

  for (const m of MODULES) {
    list.push({
      keys: `alt+${m.altKey}`,
      help: undefined,
      handler: () => {
        if (!session.can(m.permission)) {
          toasts.show(t('menu.noAccess'), 'warning');
          return;
        }
        openModuleOrExplain(m.id);
      },
    });
  }
  // One help row for all nine module keys.
  list.push({
    keys: 'alt+s',
    display: 'Alt+S K P C U M A R T',
    help: 'legend.modules',
    handler: () => false,
  });

  if (PROTOTYPE_TOOLS) {
    list.push(
      { keys: 'ctrl+shift+f', help: 'legend.feedback', handler: () => void (ui.feedback = true) },
      { keys: 'ctrl+shift+d', help: 'legend.demoPanel', handler: () => void (ui.demoPanel = true) },
    );
  }
  return list;
}
