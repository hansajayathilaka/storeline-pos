<script lang="ts">
  import type { Snippet } from 'svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';

  interface Props {
    title: string;
    query: string;
    showInactive: boolean;
    error: string;
    searchEl?: HTMLInputElement;
    onadd: () => void;
    onrefresh: () => void;
    children: Snippet;
    /** A control before the search box (the list selector). */
    selector?: Snippet;
  }
  let {
    title,
    query = $bindable(),
    showInactive = $bindable(),
    error,
    searchEl = $bindable(),
    onadd,
    onrefresh,
    children,
    selector,
  }: Props = $props();
</script>

<section class="page">
  <header>
    <h1>{title}</h1>
    <div class="buttons">
      <button class="btn" onclick={onadd}>{t('reflist.new')} <kbd>Ins</kbd></button>
      <button class="btn" onclick={onrefresh}>{t('common.refresh')} <kbd>F5</kbd></button>
    </div>
  </header>
  <div class="filters">
    {@render selector?.()}
    <label class="grow">
      <span class="th">{t('reflist.search')}</span>
      <input bind:this={searchEl} class="input" bind:value={query} />
    </label>
    <label class="chk">
      <input type="checkbox" bind:checked={showInactive} />
      {t('reflist.showInactive')}
    </label>
  </div>
  <ErrorPanel message={error} />
  {@render children()}
</section>

<style>
  .page {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    height: 100%;
    padding: var(--sp-4) var(--sp-5);
  }
  header,
  .filters {
    display: flex;
    align-items: flex-end;
    justify-content: space-between;
    gap: var(--sp-3);
  }
  h1 {
    font-size: calc(22px * var(--fs-scale));
  }
  .buttons {
    display: flex;
    gap: var(--sp-2);
  }
  .grow {
    display: flex;
    flex: 1;
    flex-direction: column;
    gap: 2px;
  }
  .chk {
    display: flex;
    align-items: center;
    gap: var(--sp-2);
    height: var(--input-h);
  }
</style>
