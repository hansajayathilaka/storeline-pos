<script lang="ts">
  import { onMount } from 'svelte';
  import { formatTimestamp } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { keys } from '../../lib/keyboard/manager.svelte';
  import { session } from '../../lib/session/session.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import type { ScreenProps } from '../../lib/shell/registry';
  import { toasts } from '../../lib/shell/toasts.svelte';
  import { numberSeriesKeys } from './series.keys';
  import { NumberSeriesState } from './series.state.svelte';

  let { tab: _tab }: ScreenProps = $props();
  const vm = new NumberSeriesState();
  const canEdit = $derived(session.can('settings.*'));

  onMount(() => void vm.load());

  $effect(() =>
    keys.mount(
      'screen',
      numberSeriesKeys({
        save: () => void save(),
        reload: () => void vm.load(),
      }),
    ),
  );

  async function save(): Promise<void> {
    if (!canEdit) return;
    const count = await vm.saveAll();
    if (count > 0) toasts.show(t('series.saved'), 'success');
  }
</script>

<section class="series">
  <header>
    <div>
      <h1>{t('series.title')}</h1>
      <p class="muted">{t('series.subtitle')}</p>
    </div>
    {#if canEdit}
      <button class="btn btn-primary" disabled={vm.saving} onclick={() => void save()}>
        {vm.saving ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    {/if}
  </header>

  <ErrorPanel message={vm.error} />

  <div class="tablewrap">
    <table>
      <thead>
        <tr>
          <th>{t('series.docType')}</th>
          <th>{t('series.prefix')}</th>
          <th class="num">{t('series.next')}</th>
          <th class="num">{t('series.padding')}</th>
          <th class="num">{t('series.lastUsed')}</th>
          <th>{t('series.yearlyReset')}</th>
          <th>{t('usr.lastLogin')}</th>
        </tr>
      </thead>
      <tbody>
        {#each vm.rows as row (row.doc_type)}
          {@const e = vm.edit(row.doc_type)}
          {#if e}
            <tr class:dirty={vm.dirtyTypes.includes(row.doc_type)}>
              <td>{t(`series.doc.${row.doc_type}`)}</td>
              <td>
                <input
                  class="input mono prefix"
                  aria-label={`${t('series.prefix')} ${row.doc_type}`}
                  value={e.prefix}
                  disabled={!canEdit}
                  oninput={(ev) => vm.setPrefix(row.doc_type, ev.currentTarget.value)}
                />
              </td>
              <td>
                <input
                  class="input num next"
                  type="number"
                  min={row.last_used + 1}
                  aria-label={t('series.nextFor', { doc: row.doc_type })}
                  value={e.next_number}
                  disabled={!canEdit}
                  onchange={(ev) => vm.setNext(row.doc_type, Number(ev.currentTarget.value))}
                />
              </td>
              <td>
                <input
                  class="input num pad"
                  type="number"
                  min="1"
                  max="10"
                  aria-label={t('series.paddingFor', { doc: row.doc_type })}
                  value={e.padding}
                  disabled={!canEdit}
                  onchange={(ev) => vm.setPadding(row.doc_type, Number(ev.currentTarget.value))}
                />
              </td>
              <td class="num mono">{row.last_used}</td>
              <td class="center">
                <input
                  type="checkbox"
                  aria-label={t('series.yearlyReset')}
                  checked={e.yearly_reset}
                  disabled={!canEdit}
                  onchange={(ev) => vm.setYearlyReset(row.doc_type, ev.currentTarget.checked)}
                />
              </td>
              <td class="muted small">
                {row.updated_at ? formatTimestamp(row.updated_at) : '—'}
              </td>
            </tr>
          {/if}
        {:else}
          <tr>
            <td colspan="7" class="empty">{vm.loading ? t('common.loading') : '—'}</td>
          </tr>
        {/each}
      </tbody>
    </table>
  </div>
</section>

<style>
  .series {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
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
  .tablewrap {
    flex: 1;
    min-height: 0;
    min-width: 0;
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
    padding: var(--sp-1) var(--sp-3);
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
  .prefix {
    width: 120px;
  }
  .next {
    width: 110px;
  }
  .pad {
    width: 80px;
  }
  .center {
    text-align: center;
  }
  .small {
    font-size: var(--fs-xs);
  }
  tr.dirty {
    background: var(--focus-fill);
  }
  .empty {
    height: 80px;
    text-align: center;
    color: var(--text-muted);
  }
</style>
