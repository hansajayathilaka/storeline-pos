<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import DateInput from '../../lib/components/DateInput.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { AUDIT_ACTIONS, AUDIT_ENTITIES, AuditState } from './audit.state.svelte';
  import { auditKeys } from './audit.keys';

  let { tab }: ScreenProps = $props();
  const businessDate = session.businessDate;
  const vm = new AuditState(
    untrack(() => tab.state),
    businessDate,
  );
  let queryEl: HTMLInputElement | undefined = $state();
  let tableEl: HTMLElement | undefined = $state();

  onMount(() => {
    void vm.run();
    queueMicrotask(() => queryEl?.focus());
  });

  $effect(() =>
    keys.mount(
      'screen',
      auditKeys({
        move: (d) => {
          vm.setCursor(vm.cursor + d);
          void focusRow();
        },
        first: () => {
          vm.setCursor(0);
          void focusRow();
        },
        last: () => {
          vm.setCursor(vm.rows.length - 1);
          void focusRow();
        },
        run: () => void vm.run(),
        next: () => void vm.next(),
        prev: () => void vm.prev(),
        focusFilters: () => queryEl?.focus(),
      }),
    ),
  );

  async function focusRow(): Promise<void> {
    await tick();
    tableEl?.querySelector<HTMLElement>(`[data-row="${vm.cursor}"]`)?.focus();
  }
</script>

<section class="page">
  <header>
    <div>
      <h1>{t('audit.title')}</h1>
      <p class="muted">{t('audit.subtitle')}</p>
    </div>
    <button class="btn" onclick={() => void vm.run()}>{t('audit.run')} <kbd>F5</kbd></button>
  </header>

  <div class="filters">
    <label class="grow">
      <span class="th">{t('audit.query')}</span>
      <input
        bind:this={queryEl}
        class="input"
        placeholder={t('audit.queryPlaceholder')}
        bind:value={vm.filters.query}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void vm.run();
          }
        }}
      />
    </label>
    <label>
      <span class="th">{t('audit.user')}</span>
      <input
        class="input mono"
        placeholder={t('audit.userPlaceholder')}
        bind:value={vm.filters.user_code}
        onkeydown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            void vm.run();
          }
        }}
      />
    </label>
    <label>
      <span class="th">{t('audit.action')}</span>
      <select
        class="input"
        aria-label={t('audit.action')}
        bind:value={vm.filters.action}
        onchange={() => void vm.run()}
      >
        <option value="">{t('audit.allActions')}</option>
        {#each AUDIT_ACTIONS as action (action)}
          <option value={action}>{action}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="th">{t('audit.entity')}</span>
      <select
        class="input"
        aria-label={t('audit.entity')}
        bind:value={vm.filters.entity}
        onchange={() => void vm.run()}
      >
        <option value="">{t('audit.allEntities')}</option>
        {#each AUDIT_ENTITIES as entity (entity)}
          <option value={entity}>{entity}</option>
        {/each}
      </select>
    </label>
    <label>
      <span class="th">{t('audit.from')}</span>
      <DateInput
        label={t('audit.from')}
        value={vm.filters.from}
        {businessDate}
        allowFuture
        onchange={(v) => {
          vm.filters.from = v;
          void vm.run();
        }}
      />
    </label>
    <label>
      <span class="th">{t('audit.to')}</span>
      <DateInput
        label={t('audit.to')}
        value={vm.filters.to}
        {businessDate}
        allowFuture
        onchange={(v) => {
          vm.filters.to = v;
          void vm.run();
        }}
      />
    </label>
  </div>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('audit.time')}</th>
          <th>{t('audit.user')}</th>
          <th>{t('audit.action')}</th>
          <th>{t('audit.entity')}</th>
          <th>{t('audit.detail')}</th>
        </tr>
      </thead>
      <tbody bind:this={tableEl}>
        {#each vm.rows as row, i (row.id)}
          <tr
            data-row={i}
            tabindex={i === vm.cursor ? 0 : -1}
            class:cur={i === vm.cursor}
            onfocus={() => (vm.cursor = i)}
          >
            <td class="mono">{formatTimestamp(row.at)}</td>
            <td class="mono">{row.user_code}</td>
            <td class="mono login">{row.action}</td>
            <td>{row.entity}</td>
            <td class="detail">{row.detail}</td>
          </tr>
        {:else}
          <tr>
            <td colspan="5" class="empty">
              {vm.loading ? t('common.loading') : t('audit.empty')}
            </td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>

  <footer>
    <span class="muted">
      {t('audit.count', { total: vm.total })} · {t('audit.page', {
        page: vm.page,
        pages: vm.pages,
      })}
    </span>
    <span class="muted hint">
      <kbd>PgUp</kbd> / <kbd>PgDn</kbd>
      {t('legend.page')} · <kbd>Alt+F</kbd>
      {t('legend.filters')}
    </span>
    <div class="pager">
      <button class="btn" disabled={vm.offset === 0} onclick={() => void vm.prev()}>
        {t('audit.prev')}
      </button>
      <button
        class="btn"
        disabled={vm.offset + vm.limit >= vm.total}
        onclick={() => void vm.next()}
      >
        {t('audit.next')}
      </button>
    </div>
  </footer>
</section>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    min-height: 0;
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
  .filters {
    display: flex;
    flex-wrap: wrap;
    align-items: flex-end;
    gap: var(--sp-2) var(--sp-3);
  }
  .filters label {
    display: flex;
    flex: 1 1 130px;
    flex-direction: column;
    gap: 2px;
    min-width: 0;
  }
  .filters label.grow {
    flex: 2 1 240px;
  }
  .tablewrap {
    flex: 1;
    min-height: 0;
    overflow: auto;
    border: 1px solid var(--border);
    border-radius: var(--radius);
    background: var(--surface);
  }
  table {
    width: 100%;
    border-collapse: collapse;
  }
  th,
  td {
    padding: 0 var(--sp-3);
    height: var(--row-h);
    border-bottom: 1px solid var(--border);
    text-align: left;
    white-space: nowrap;
  }
  th {
    position: sticky;
    top: 0;
    background: var(--surface-2);
  }
  tr.cur {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .login {
    font-weight: 600;
  }
  .detail {
    max-width: 480px;
    overflow: hidden;
    text-overflow: ellipsis;
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
  footer {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: var(--sp-3);
    flex-wrap: wrap;
  }
  .hint {
    font-size: var(--fs-xs);
  }
  .pager {
    display: flex;
    gap: var(--sp-2);
  }
</style>
