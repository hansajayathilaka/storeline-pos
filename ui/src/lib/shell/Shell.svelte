<script lang="ts">
  import { onMount, untrack } from 'svelte';
  import Confirm from '../components/Confirm.svelte';
  import Toasts from '../components/Toasts.svelte';
  import { t } from '../i18n';
  import { keys } from '../keyboard/manager.svelte';
  import { session } from '../session/session.svelte';
  import { theme } from '../theme/theme.svelte';
  import ChangeSecretDialog from '../../screens/f01-auth/ChangeSecretDialog.svelte';
  import Calculator from './Calculator.svelte';
  import CommandPalette from './CommandPalette.svelte';
  import DemoPanel from './DemoPanel.svelte';
  import FeedbackNote from './FeedbackNote.svelte';
  import HelpOverlay from './HelpOverlay.svelte';
  import LockScreen from './LockScreen.svelte';
  import ModuleMenu from './ModuleMenu.svelte';
  import { resolveScreen } from './registry';
  import { shellBindings } from './shell.keys';
  import StatusBar from './StatusBar.svelte';
  import TabBar from './TabBar.svelte';
  import { tabs } from './tabs.svelte';
  import { focusScreen, ui } from './ui.svelte';

  // Tabs and theme follow the signed-in user (also on quick switch).
  $effect.pre(() => {
    const id = session.user?.id ?? null;
    const code = session.user?.code;
    // setUser reads and writes the tab list; only the signed-in user is a dependency here.
    untrack(() => {
      tabs.setUser(id);
      theme.forUser(code);
    });
  });

  $effect(() => keys.mount('global', shellBindings()));

  const active = $derived(tabs.active);
  const def = $derived(active ? resolveScreen(active.screen) : undefined);

  // The menu auto-collapses to the 64 px rail below 1440 px and on counter screens (plan §8).
  function autoCollapse(): void {
    if (window.innerWidth < 1440) ui.menuCollapsed = true;
  }
  onMount(() => {
    ui.menuCollapsed = window.innerWidth < 1440 ? true : ui.menuCollapsed;
    focusScreen();
  });
  $effect(() => {
    if (def?.counter) ui.menuCollapsed = true;
  });
</script>

<svelte:window onresize={autoCollapse} />

<div class="shell" aria-hidden={session.locked ? 'true' : undefined} inert={session.locked}>
  <ModuleMenu />
  <div class="main">
    <TabBar />
    <div
      id="screen-area"
      class="screen"
      class:counter={def?.counter}
      tabindex="-1"
      role="region"
      aria-label={active?.title ?? t('screen.area')}
    >
      {#if active && def}
        {#key active.id}
          {#await def.load()}
            <p class="loading muted">{t('common.loading')}</p>
          {:then mod}
            {@const Screen = mod.default}
            <Screen tab={active} />
          {:catch err}
            {console.error('screen load failed', err)}
            <p class="loading neg">
              {t('common.screenFailed')}
              {err instanceof Error ? ` — ${err.message}` : ''}
            </p>
          {/await}
        {/key}
      {/if}
    </div>
    <StatusBar />
  </div>
</div>

{#if ui.palette}<CommandPalette />{/if}
{#if ui.changeSecret}<ChangeSecretDialog onclose={() => (ui.changeSecret = false)} />{/if}
{#if ui.help}<HelpOverlay />{/if}
{#if ui.calculator}<Calculator />{/if}
{#if ui.demoPanel}<DemoPanel />{/if}
{#if ui.feedback}<FeedbackNote />{/if}
<Confirm />
{#if session.locked}<LockScreen />{/if}
<Toasts />

<style>
  .shell {
    display: flex;
    height: 100%;
    min-width: 0;
  }
  .main {
    display: flex;
    flex-direction: column;
    flex: 1;
    min-width: 0;
  }
  .screen {
    flex: 1;
    min-height: 0;
    min-width: 0;
    overflow-y: auto;
    overflow-x: hidden; /* every dense table scrolls inside its own region (plan §8: no page-level scroll at 1366) */
    background: var(--bg);
  }
  .screen.counter {
    font-size: var(--fs-counter);
  }
  .loading {
    padding: var(--sp-6);
  }
</style>
