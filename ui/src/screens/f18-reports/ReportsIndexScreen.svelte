<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import {
    REPORTS,
    REPORT_GROUPS,
    reportModule,
    type ReportDef,
  } from '../../lib/reports/catalogue';
  import { session } from '../../lib/session/session.svelte';
  import { openScreen } from '../../lib/shell/navigation';
  import { moduleOn } from '../../lib/shell/modules';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { reportsIndexKeys } from './reports.keys';
  import { ReportsIndexState } from './reports.state.svelte';

  let { tab }: ScreenProps = $props();
  const vm = new ReportsIndexState(untrack(() => tab.state));
  let grid: HTMLElement | undefined = $state();

  const groups = $derived(
    REPORT_GROUPS.map((group) => ({
      group,
      reports: REPORTS.filter(
        (r) => r.group === group && session.can(r.permission) && moduleOn(reportModule(r)),
      ),
    })).filter((g) => g.reports.length > 0),
  );
  const flat = $derived(groups.flatMap((g) => g.reports));

  onMount(() => {
    queueMicrotask(() => focusRow());
  });

  $effect(() =>
    keys.mount(
      'screen',
      reportsIndexKeys({
        move: (d) => {
          vm.setCursor(clamp(vm.cursor + d));
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(Math.max(0, flat.length - 1));
          void focusRow();
        },
        open: () => void open(flat[vm.cursor]),
      }),
    ),
  );

  function clamp(index: number): number {
    return Math.max(0, Math.min(flat.length - 1, index));
  }

  async function focusRow(): Promise<void> {
    await tick();
    grid?.querySelector<HTMLElement>(`[data-report="${vm.cursor}"]`)?.focus();
  }

  async function open(def: ReportDef | undefined): Promise<void> {
    if (!def) return;
    if (!def.available) {
      toasts.show(t('rep.notAvailable'), 'info');
      return;
    }
    await openScreen('reports.view', { id: def.id }, t(def.titleKey));
  }

  function indexOf(def: ReportDef): number {
    return flat.indexOf(def);
  }
</script>

<section class="index">
  <header>
    <div>
      <h1>{t('rep.title')}</h1>
      <p class="muted">{t('rep.subtitle')}</p>
    </div>
    <span class="count">{t('report.rows', { count: flat.length })}</span>
  </header>

  <div class="groups" bind:this={grid}>
    {#each groups as g (g.group)}
      <section class="group" aria-label={t(`rep.group.${g.group}`)}>
        <h2 class="th">{t(`rep.group.${g.group}`)}</h2>
        <ul>
          {#each g.reports as def (def.id)}
            {@const i = indexOf(def)}
            <li>
              <button
                class="report"
                class:cur={i === vm.cursor}
                class:disabled={!def.available}
                data-report={i}
                tabindex={i === vm.cursor ? 0 : -1}
                onfocus={() => (vm.cursor = i)}
                onclick={() => void open(def)}
              >
                <span class="name">{t(def.titleKey)}</span>
                {#if !def.available}
                  <span class="soon">{t('rep.unavailable')}</span>
                {/if}
              </button>
            </li>
          {/each}
        </ul>
      </section>
    {:else}
      <p class="muted empty">{t('rep.empty')}</p>
    {/each}
  </div>

  <p class="muted hint">
    <kbd>↑↓</kbd> · <kbd>Enter</kbd>
    {t('rep.open')}
  </p>
</section>

<style>
  .index {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    height: 100%;
    min-width: 0;
    padding: var(--sp-4) var(--sp-5);
  }
  header {
    display: flex;
    align-items: flex-start;
    justify-content: space-between;
    gap: var(--sp-4);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .count {
    color: var(--text-muted);
    font-size: var(--fs-small);
    white-space: nowrap;
  }
  .groups {
    flex: 1;
    min-height: 0;
    overflow-y: auto;
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(280px, 1fr));
    align-content: start;
    gap: var(--sp-4);
  }
  .group {
    min-width: 0;
  }
  .group h2 {
    margin-bottom: var(--sp-1);
  }
  .group ul {
    list-style: none;
    margin: 0;
    padding: 0;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .report {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-2);
    width: 100%;
    min-height: var(--row-h);
    padding: 0 var(--sp-3);
    border: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .group li:last-child .report {
    border-bottom: 0;
  }
  .report:hover {
    background: var(--surface-2);
  }
  .report.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .report.disabled {
    color: var(--text-muted);
    cursor: default;
  }
  .soon {
    font-size: calc(10.5px * var(--fs-scale));
    letter-spacing: 0.04em;
    text-transform: uppercase;
  }
  .empty {
    padding: var(--sp-4);
  }
  .hint {
    font-size: var(--fs-xs);
  }
</style>
