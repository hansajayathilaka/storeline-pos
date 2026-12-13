<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import type { DashboardTile } from '../../lib/api/types';
  import { formatDate, formatMoney, formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import { openScreen } from '../../lib/shell/navigation';
  import { findEntry, MODULES } from '../../lib/shell/menu';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { dashboardKeys } from './dashboard.keys';
  import { DashboardState, TILE_TARGET } from './dashboard.state.svelte';

  let { tab }: ScreenProps = $props();
  // The cursor lives in the tab so it survives switching tabs (ui-guidelines §1).
  const dash = new DashboardState(untrack(() => tab.state));
  let grid: HTMLElement | undefined = $state();

  const QUICK = [
    { screen: 'sales.invoice.new', label: 'menu.sales.newInvoice', key: 'F2' },
    { screen: 'items.list', label: 'menu.stock.items', key: 'Alt+K' },
    { screen: 'customers.list', label: 'menu.customers.list', key: 'Alt+C' },
    { screen: 'grn.new', label: 'menu.purchasing.newGrn', key: 'Alt+P' },
    { screen: 'sales.daily_summary', label: 'menu.sales.dailySummary', key: 'Alt+S' },
    { screen: 'reports.index', label: 'menu.reports.index', key: 'Alt+R' },
  ];
  const quick = $derived(QUICK.filter((q) => session.can(findEntry(q.screen)?.permission)));
  const accountsLater = $derived(
    MODULES.find((m) => m.id === 'accounts' && session.can(m.permission)) !== undefined,
  );

  const greeting = $derived(
    session.user
      ? t('dashboard.greeting', { name: session.user.full_name.split(' ')[0] ?? '' })
      : '',
  );

  onMount(() => void dash.load());

  function columns(): number {
    if (!grid) return 1;
    const cols = getComputedStyle(grid).gridTemplateColumns.split(' ').length;
    return Math.max(1, cols);
  }

  async function focusCursor(): Promise<void> {
    await tick();
    grid?.querySelector<HTMLElement>(`[data-tile="${dash.cursor}"]`)?.focus();
  }

  function setCursor(i: number): void {
    const n = dash.data?.tiles.length ?? 0;
    if (n === 0) return;
    dash.cursor = Math.max(0, Math.min(n - 1, i));
    void focusCursor();
  }

  function activate(tile: DashboardTile): void {
    const target = TILE_TARGET[tile.key];
    if (!target) return;
    const perm = findEntry(target)?.permission;
    if (!session.can(perm)) {
      toasts.show(t('menu.noAccess'), 'warning');
      return;
    }
    void openScreen(target);
  }

  $effect(() =>
    keys.mount(
      'screen',
      dashboardKeys({
        move: (dx, dy) => setCursor(dash.cursor + dx + dy * columns()),
        first: () => setCursor(0),
        last: () => setCursor(Number.MAX_SAFE_INTEGER),
        open: () => {
          const tile = dash.data?.tiles[dash.cursor];
          if (tile && grid?.contains(document.activeElement)) activate(tile);
          else return false;
        },
        refresh: () => void dash.load(),
      }),
    ),
  );

  function value(tile: DashboardTile): string {
    if (tile.kind === 'money') return formatMoney(Number(tile.value));
    if (tile.kind === 'datetime')
      return tile.value ? formatTimestamp(String(tile.value)) : t('status.never');
    return String(tile.value);
  }
</script>

<section class="dash">
  <header>
    <div>
      <h1>{greeting}</h1>
      <p class="muted">
        {t(`role.${session.roleCode}`)} · {t('dashboard.businessDate', {
          date: formatDate(session.businessDate),
        })}
      </p>
    </div>
    <p class="staticnote">{t('dashboard.staticNote')}</p>
  </header>

  {#if dash.error}
    <p class="neg" role="alert">{dash.error}</p>
  {/if}

  <div
    class="tiles"
    bind:this={grid}
    role="group"
    aria-label={t('dashboard.tiles')}
    aria-busy={dash.loading}
  >
    {#each dash.data?.tiles ?? [] as tile, i (tile.key)}
      <button
        class="tile {tile.tone ?? 'normal'}"
        data-tile={i}
        tabindex={i === dash.cursor ? 0 : -1}
        onfocus={() => (dash.cursor = i)}
        onclick={() => activate(tile)}
      >
        <span class="th">{t(`tile.${tile.key}`)}</span>
        <span class="val num" class:neg={tile.tone === 'danger'}>{value(tile)}</span>
        {#if tile.secondary !== undefined}
          <span class="sub">
            {t('tile.sales_today.credit', { amount: formatMoney(tile.secondary) })}
          </span>
        {:else}
          <span class="sub">{t(`tile.${tile.key}.hint`)}</span>
        {/if}
        {#if TILE_TARGET[tile.key]}<kbd class="open">Enter</kbd>{/if}
      </button>
    {:else}
      {#if dash.loading}
        {#each [0, 1, 2, 3] as n (n)}<div class="tile skeleton" aria-hidden="true"></div>{/each}
      {/if}
    {/each}
  </div>

  <h2 class="th">{t('dashboard.quick')}</h2>
  <div class="quick">
    {#each quick as q (q.screen)}
      <button class="btn" onclick={() => void openScreen(q.screen)}>
        {t(q.label)} <kbd>{q.key}</kbd>
      </button>
    {/each}
  </div>
  {#if accountsLater}<p class="muted small">{t('dashboard.accountsLater')}</p>{/if}

  <h2 class="th">{t('dashboard.recent')}</h2>
  <div class="recent">
    {#each dash.data?.recent_invoices ?? [] as inv (inv.id)}
      <button
        class="recentrow"
        onclick={() => void openScreen('sales.invoice.view', { id: inv.id }, inv.number)}
      >
        <span class="mono">{inv.number}</span>
        <span class="mono">{formatDate(inv.business_date)}</span>
        <span class="who">{inv.customer_name}</span>
        <span class="num">{formatMoney(inv.totals.net_total)}</span>
        <span class="pill" class:void={inv.status === 'VOID'}>
          {inv.status === 'VOID' ? t('invoices.statusVoid') : t('invoices.statusPosted')}
        </span>
      </button>
    {:else}
      <p class="muted small">{t('dashboard.noRecent')}</p>
    {/each}
  </div>
</section>

<style>
  .dash {
    display: flex;
    flex-direction: column;
    gap: var(--sp-4);
    padding: var(--sp-5) var(--sp-6);
    max-width: 1180px;
  }
  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: var(--sp-4);
  }
  h1 {
    font-size: 24px;
  }
  .staticnote {
    max-width: 320px;
    padding: var(--sp-1) var(--sp-3);
    border: 1px dashed var(--border-strong);
    border-radius: var(--radius);
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
  .tiles {
    display: grid;
    grid-template-columns: repeat(auto-fill, minmax(230px, 1fr));
    gap: var(--sp-3);
  }
  .tile {
    position: relative;
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-height: 116px;
    padding: var(--sp-3) var(--sp-4);
    border: 1px solid var(--border);
    border-top: 3px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
    text-align: left;
    cursor: pointer;
  }
  .tile:hover {
    background: var(--surface-2);
  }
  .tile:focus-visible {
    outline-offset: 0;
    background: var(--focus-fill);
  }
  .tile.good {
    border-top-color: var(--success);
  }
  .tile.warning {
    border-top-color: var(--warning);
  }
  .tile.danger {
    border-top-color: var(--danger);
  }
  .val {
    margin-top: auto;
    font-size: 26px;
    font-weight: 650;
    text-align: left;
    letter-spacing: -0.01em;
  }
  .sub {
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
  .open {
    position: absolute;
    top: 8px;
    right: 8px;
    opacity: 0;
  }
  .tile:focus-visible .open,
  .tile:hover .open {
    opacity: 1;
  }
  .skeleton {
    background: linear-gradient(90deg, var(--surface-2), var(--surface-3), var(--surface-2));
    border-top-color: var(--border);
  }
  .quick {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
  }
  .recent {
    display: flex;
    flex-direction: column;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
    overflow: hidden;
  }
  .recentrow {
    display: grid;
    grid-template-columns: 110px 100px minmax(140px, 1fr) 130px 70px;
    gap: var(--sp-2);
    align-items: center;
    min-height: 30px;
    padding: 2px var(--sp-3);
    border: 0;
    border-bottom: 1px solid var(--border);
    background: transparent;
    text-align: left;
    cursor: pointer;
  }
  .recentrow:last-child {
    border-bottom: 0;
  }
  .recentrow:hover {
    background: var(--surface-2);
  }
  .who {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .pill {
    justify-self: start;
    padding: 0 6px;
    border-radius: 3px;
    background: var(--success-bg, #e5f4ec);
    color: var(--success);
    font-size: 10.5px;
    font-weight: 700;
  }
  .pill.void {
    background: var(--danger-bg);
    color: var(--danger);
  }
  .small {
    font-size: var(--fs-xs);
  }
</style>
