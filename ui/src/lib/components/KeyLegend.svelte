<script lang="ts">
  import { t } from '../i18n';
  import type { LegendItem } from '../keyboard/manager.svelte';

  let { items, compact = false }: { items: LegendItem[]; compact?: boolean } = $props();
</script>

<ul class:compact>
  {#each items as item (item.scope + item.keys + item.label)}
    <li><kbd>{item.keys}</kbd><span>{t(item.label)}</span></li>
  {/each}
</ul>

<style>
  ul {
    display: flex;
    flex-wrap: nowrap;
    gap: var(--sp-3);
    margin: 0;
    padding: 0;
    list-style: none;
    overflow: hidden;
    min-width: 0;
  }
  li {
    display: inline-flex;
    align-items: center;
    gap: 5px;
    white-space: nowrap;
    font-size: var(--fs-xs);
    color: var(--text-muted);
  }
  .compact kbd {
    font-size: calc(11px * var(--fs-scale));
    padding: 0 5px;
  }
</style>
