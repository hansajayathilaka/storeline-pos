<script lang="ts">
  import X from '@lucide/svelte/icons/x';
  import { t } from '../i18n';
  import { closeActiveTab } from './navigation';
  import { resolveScreen } from './registry';
  import { tabs } from './tabs.svelte';
  import { focusScreen } from './ui.svelte';

  function close(id: string): void {
    if (tabs.active?.id === id) void closeActiveTab();
    else tabs.close(id);
  }
</script>

<div class="bar" role="tablist" aria-label={t('tabs.label')}>
  {#each tabs.visible as tab, i (tab.id)}
    {@const active = tabs.active?.id === tab.id}
    {@const closable = resolveScreen(tab.screen).closable !== false}
    <div class="tab" class:active role="presentation">
      <button
        class="tabbtn"
        role="tab"
        aria-selected={active}
        tabindex={active ? 0 : -1}
        title={i < 9 ? `${tab.title} (Alt+${i + 1})` : tab.title}
        onclick={() => {
          tabs.activate(tab.id);
          focusScreen();
        }}
      >
        {#if tab.dirty}<span class="dot" role="img" aria-label={t('tabs.unsaved')}></span>{/if}
        <span class="title">{tab.title}</span>
        {#if i < 9}<span class="idx">{i + 1}</span>{/if}
      </button>
      {#if closable}
        <button
          class="x"
          aria-label={t('tabs.close', { title: tab.title })}
          tabindex="-1"
          onclick={() => close(tab.id)}
        >
          <X size={13} />
        </button>
      {/if}
    </div>
  {/each}
</div>

<style>
  .bar {
    display: flex;
    align-items: stretch;
    height: var(--tabbar-h);
    background: var(--surface-2);
    border-bottom: 1px solid var(--border);
    overflow: hidden;
    flex: none;
  }
  .tab {
    position: relative;
    display: flex;
    align-items: center;
    min-width: 0;
    max-width: 220px;
    flex: 0 1 auto;
    border-right: 1px solid var(--border);
    color: var(--text-muted);
  }
  .tab.active {
    background: var(--surface);
    color: var(--text);
    font-weight: 600;
  }
  .tab.active::after {
    content: '';
    position: absolute;
    left: 0;
    right: 0;
    bottom: -1px;
    height: 3px;
    background: var(--primary);
  }
  .tabbtn {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    min-width: 0;
    height: 100%;
    padding: 0 var(--sp-2) 0 var(--sp-3);
    border: 0;
    background: transparent;
    color: inherit;
    font-weight: inherit;
    cursor: pointer;
  }
  .tabbtn:focus-visible {
    outline-offset: -2px;
  }
  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .idx {
    font-family: var(--font-mono);
    font-size: calc(10px * var(--fs-scale));
    color: var(--text-faint);
  }
  .dot {
    width: 8px;
    height: 8px;
    border-radius: 50%;
    background: var(--warning);
    flex: none;
  }
  .x {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    margin-right: var(--sp-1);
    border: 0;
    border-radius: 3px;
    background: transparent;
    color: var(--text-faint);
    cursor: pointer;
  }
  .x:hover {
    background: var(--surface-3);
    color: var(--text);
  }
</style>
