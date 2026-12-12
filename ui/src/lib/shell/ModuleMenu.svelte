<script lang="ts">
  import { tick } from 'svelte';
  import Boxes from '@lucide/svelte/icons/boxes';
  import ChevronRight from '@lucide/svelte/icons/chevron-right';
  import Factory from '@lucide/svelte/icons/factory';
  import Landmark from '@lucide/svelte/icons/landmark';
  import ChartColumn from '@lucide/svelte/icons/chart-column';
  import Moon from '@lucide/svelte/icons/moon';
  import PanelLeft from '@lucide/svelte/icons/panel-left';
  import Settings from '@lucide/svelte/icons/settings';
  import ShoppingCart from '@lucide/svelte/icons/shopping-cart';
  import Sun from '@lucide/svelte/icons/sun';
  import Truck from '@lucide/svelte/icons/truck';
  import Users from '@lucide/svelte/icons/users';
  import Wrench from '@lucide/svelte/icons/wrench';
  import type { Component } from 'svelte';
  import { t } from '../i18n';
  import { keys } from '../keyboard/manager.svelte';
  import { session } from '../session/session.svelte';
  import { theme } from '../theme/theme.svelte';
  import { MODULES, type MenuEntry, type MenuModule } from './menu';
  import { openModuleOrExplain } from './actions';
  import { openScreen } from './navigation';
  import { isRegistered } from './registry';
  import { focusScreen, ui } from './ui.svelte';
  import { toasts } from './toasts.svelte';

  const ICONS: Record<string, Component<{ size?: number; strokeWidth?: number }>> = {
    sales: ShoppingCart,
    stock: Boxes,
    purchasing: Truck,
    customers: Users,
    suppliers: Factory,
    mechanics: Wrench,
    accounts: Landmark,
    reports: ChartColumn,
    settings: Settings,
  };

  const visible = $derived(
    MODULES.filter(
      (m) =>
        session.can(m.permission) &&
        (m.disabled || m.entries.some((e) => session.can(e.permission))),
    ),
  );
  const entriesOf = (m: MenuModule) => m.entries.filter((e) => session.can(e.permission));

  let nav: HTMLElement | undefined = $state();
  let navFocused = $state(false);
  let flyoutTop = $state(0);

  // Alt+letter (or a click) sets ui.openModule; move focus to the first entry once it renders.
  $effect(() => {
    const id = ui.openModule;
    if (!id) return;
    const mod = MODULES.find((m) => m.id === id);
    void tick().then(() => {
      const btn = nav?.querySelector<HTMLElement>(`[data-module="${id}"]`);
      if (btn && ui.menuCollapsed) flyoutTop = btn.offsetTop;
      if (mod && entriesOf(mod).length > 0)
        nav?.querySelector<HTMLElement>(`[data-entry-of="${id}"]`)?.focus();
    });
  });

  // Legend rows for the menu; the real navigation is the local keydown handler below.
  $effect(() =>
    keys.mount(
      'dialog',
      [
        {
          keys: 'arrowdown',
          handler: () => false,
          legend: 'legend.move',
          display: '↑↓',
          when: () => navFocused,
        },
        { keys: 'enter', handler: () => false, legend: 'legend.open', when: () => navFocused },
        {
          keys: 'escape',
          handler: () => false,
          legend: 'legend.backToScreen',
          when: () => navFocused,
        },
      ],
      { modal: false },
    ),
  );

  function navItems(): HTMLElement[] {
    return nav ? [...nav.querySelectorAll<HTMLElement>('[data-nav]')] : [];
  }

  function onNavKey(e: KeyboardEvent): void {
    const items = navItems();
    const i = items.indexOf(document.activeElement as HTMLElement);
    const move = (to: number): void => {
      e.preventDefault();
      items[(to + items.length) % items.length]?.focus();
    };
    switch (e.key) {
      case 'ArrowDown':
        return move(i + 1);
      case 'ArrowUp':
        return move(i - 1);
      case 'Home':
        return move(0);
      case 'End':
        return move(items.length - 1);
      case 'ArrowRight': {
        const id = (document.activeElement as HTMLElement | null)?.dataset.module;
        if (id) {
          e.preventDefault();
          openModuleOrExplain(id);
        }
        return;
      }
      case 'ArrowLeft':
        e.preventDefault();
        ui.openModule = null;
        return;
      case 'Escape':
        e.preventDefault();
        e.stopPropagation();
        ui.openModule = null;
        focusScreen();
    }
  }

  function toggleModule(m: MenuModule): void {
    if (m.disabled) {
      toasts.show(t('menu.accountsLater'), 'info');
      return;
    }
    ui.openModule = ui.openModule === m.id ? null : m.id;
  }

  function onWindowMouseDown(e: MouseEvent): void {
    if (ui.openModule && nav && !nav.contains(e.target as Node)) ui.openModule = null;
  }

  /** Underline the Alt letter inside a label. */
  function parts(label: string, altKey: string): [string, string, string] {
    const i = label.toLowerCase().indexOf(altKey);
    return i < 0 ? [label, '', ''] : [label.slice(0, i), label.charAt(i), label.slice(i + 1)];
  }
</script>

<svelte:window onmousedown={onWindowMouseDown} />

<!-- svelte-ignore a11y_no_noninteractive_element_interactions -->
<nav
  bind:this={nav}
  class="menu"
  class:rail={ui.menuCollapsed}
  aria-label={t('menu.label')}
  onkeydown={onNavKey}
  onfocusin={() => (navFocused = true)}
  onfocusout={(e) => {
    if (!nav?.contains(e.relatedTarget as Node | null)) navFocused = false;
  }}
>
  <div class="brand">
    <span class="mark" aria-hidden="true"></span>
    {#if !ui.menuCollapsed}
      <span class="name">{t('app.name')}</span>
    {/if}
  </div>

  <ul class="modules">
    {#each visible as m (m.id)}
      {@const Icon = ICONS[m.id]}
      {@const open = ui.openModule === m.id}
      <li>
        <button
          class="module"
          class:open
          class:disabled={m.disabled}
          data-nav
          data-module={m.id}
          aria-expanded={m.disabled ? undefined : open}
          aria-haspopup={m.disabled ? undefined : 'menu'}
          aria-disabled={m.disabled ? 'true' : undefined}
          aria-label={t(m.labelKey)}
          title={`${t(m.labelKey)} (Alt+${m.altKey.toUpperCase()})`}
          onclick={() => toggleModule(m)}
        >
          {#if Icon}<Icon size={ui.menuCollapsed ? 20 : 18} strokeWidth={1.75} />{/if}
          {#if ui.menuCollapsed}
            {@const [a, b, c] = parts(t(`${m.labelKey}.short`), m.altKey)}
            <span class="short">{a}<u>{b}</u>{c}</span>
          {:else}
            {@const [a, b, c] = parts(t(m.labelKey), m.altKey)}
            <span class="label">{a}<u>{b}</u>{c}</span>
            <span class="alt">Alt+{m.altKey.toUpperCase()}</span>
            {#if !m.disabled}<ChevronRight size={14} class="chev" />{/if}
          {/if}
        </button>

        {#if open && !ui.menuCollapsed}
          <ul class="entries" role="menu" aria-label={t(m.labelKey)}>
            {#each entriesOf(m) as e (e.screen)}
              {@render entry(m, e)}
            {/each}
          </ul>
        {/if}
      </li>
    {/each}
  </ul>

  {#if ui.openModule && ui.menuCollapsed}
    {@const m = MODULES.find((x) => x.id === ui.openModule)}
    {#if m}
      <ul class="flyout" role="menu" aria-label={t(m.labelKey)} style="top: {flyoutTop}px">
        <li class="flyout-title">{t(m.labelKey)}</li>
        {#each entriesOf(m) as e (e.screen)}
          {@render entry(m, e)}
        {/each}
      </ul>
    {/if}
  {/if}

  <div class="foot">
    <button class="tool" data-nav onclick={() => theme.toggle()} title={t('action.toggleTheme')}>
      {#if theme.current === 'dark'}<Sun size={16} />{:else}<Moon size={16} />{/if}
      {#if !ui.menuCollapsed}<span>
          {theme.current === 'dark' ? t('theme.light') : t('theme.dark')}
        </span>{/if}
    </button>
    <button
      class="tool"
      data-nav
      onclick={() => (ui.menuCollapsed = !ui.menuCollapsed)}
      title={`${t('action.toggleMenu')} (Ctrl+B)`}
    >
      <PanelLeft size={16} />
      {#if !ui.menuCollapsed}<span>{t('menu.collapse')}</span><span class="alt">Ctrl+B</span>{/if}
    </button>
  </div>
</nav>

{#snippet entry(m: MenuModule, e: MenuEntry)}
  <li role="none">
    <button
      class="entry"
      role="menuitem"
      data-nav
      data-entry-of={m.id}
      onclick={() => {
        ui.openModule = null;
        void openScreen(e.screen);
      }}
    >
      <span class="etitle">{t(e.titleKey)}</span>
      {#if !isRegistered(e.screen)}<span class="soon">
          {e.phase === 'P1' ? t('menu.later') : t('menu.soon')}
        </span>{/if}
      {#if e.shortcut}<kbd>{e.shortcut}</kbd>{/if}
    </button>
  </li>
{/snippet}

<style>
  .menu {
    position: relative;
    z-index: var(--z-menu);
    display: flex;
    flex-direction: column;
    width: var(--menu-w);
    flex: none;
    background: var(--sidebar);
    color: var(--sidebar-text);
    border-right: 1px solid var(--sidebar-border);
  }
  .menu.rail {
    width: var(--rail-w);
  }
  .brand {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--tabbar-h);
    padding: 0 var(--sp-3);
    border-bottom: 1px solid var(--sidebar-border);
    justify-content: flex-start;
  }
  .rail .brand {
    justify-content: center;
    padding: 0;
  }
  .mark {
    width: 22px;
    height: 22px;
    border-radius: 5px;
    background: linear-gradient(135deg, var(--primary) 0 50%, #2bb39a 50% 100%);
    flex: none;
    box-shadow: inset 0 0 0 2px rgb(255 255 255 / 14%);
  }
  .name {
    font-weight: 700;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    font-size: 13px;
  }
  .modules {
    list-style: none;
    margin: 0;
    padding: var(--sp-2) 0;
    flex: 1;
    overflow-y: auto;
    overflow-x: hidden;
  }
  .module,
  .tool {
    position: relative;
    display: flex;
    align-items: center;
    gap: var(--sp-3);
    width: 100%;
    min-height: 36px;
    padding: 0 var(--sp-4);
    border: 0;
    border-left: 3px solid transparent;
    background: transparent;
    color: var(--sidebar-text);
    text-align: left;
    cursor: pointer;
  }
  .rail .module {
    flex-direction: column;
    justify-content: center;
    gap: 3px;
    min-height: 54px;
    padding: 4px 0;
  }
  .rail .tool {
    justify-content: center;
    padding: 0;
  }
  .module:hover,
  .tool:hover {
    background: var(--sidebar-hover);
  }
  .module.open {
    background: var(--sidebar-hover);
    border-left-color: var(--primary);
  }
  .module.disabled {
    color: var(--sidebar-muted);
    cursor: not-allowed;
  }
  .module :global(svg) {
    flex: none;
  }
  .short {
    font-size: 11px;
    line-height: 1;
    color: var(--sidebar-muted);
  }
  .short u,
  .label u {
    text-decoration-thickness: 2px;
    text-underline-offset: 2px;
    color: var(--sidebar-text);
  }
  .label {
    flex: 1;
  }
  .alt {
    font-size: 11px;
    color: var(--sidebar-muted);
    font-family: var(--font-mono);
  }
  .module :global(.chev) {
    color: var(--sidebar-muted);
  }
  .module:focus-visible,
  .tool:focus-visible,
  .entry:focus-visible {
    outline-offset: -2px;
  }
  .entries {
    list-style: none;
    margin: 0;
    padding: 0 0 var(--sp-2);
    background: var(--sidebar-hover);
  }
  .entries .entry {
    padding-left: 44px;
  }
  .flyout {
    position: absolute;
    left: 100%;
    z-index: var(--z-menu);
    min-width: 260px;
    margin: 0;
    padding: var(--sp-1) 0;
    list-style: none;
    background: var(--sidebar);
    border: 1px solid var(--sidebar-border);
    border-left: 0;
    border-radius: 0 6px 6px 0;
    box-shadow: var(--shadow-pop);
  }
  .flyout-title {
    padding: var(--sp-1) var(--sp-4);
    font-size: 11px;
    letter-spacing: 0.08em;
    text-transform: uppercase;
    color: var(--sidebar-muted);
  }
  .entry {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--row-h);
    padding: 0 var(--sp-4);
    border: 0;
    background: transparent;
    color: var(--sidebar-text);
    text-align: left;
    cursor: pointer;
  }
  .entry:hover,
  .entry:focus-visible {
    background: var(--sidebar-active);
    color: #fff;
  }
  .etitle {
    flex: 1;
  }
  .soon {
    font-size: 10.5px;
    letter-spacing: 0.04em;
    text-transform: uppercase;
    color: var(--sidebar-muted);
  }
  .entry:hover .soon,
  .entry:focus-visible .soon {
    color: #d9efe9;
  }
  .entry kbd {
    background: transparent;
    color: inherit;
    border-color: var(--sidebar-border);
  }
  .foot {
    border-top: 1px solid var(--sidebar-border);
    padding: var(--sp-1) 0;
  }
  .foot .tool {
    min-height: var(--row-h);
    font-size: var(--fs-small);
    color: var(--sidebar-muted);
  }
  .foot .tool span:first-of-type {
    flex: 1;
  }
</style>
