<script lang="ts">
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { RefListEntry } from '../../lib/api/types';
  import Modal from '../../lib/components/Modal.svelte';
  import { t } from '../../lib/i18n';
  import { errorText, usageText } from './refdata.state.svelte';

  interface Props {
    source: RefListEntry;
    entries: RefListEntry[];
    onchoose: (target: RefListEntry) => void;
    onclose: () => void;
  }
  let { source, entries, onchoose, onclose }: Props = $props();

  // A model merges only into a model of the same brand (F03-BR-003).
  const targets = $derived(
    entries.filter(
      (e) => e.is_active && e.id !== source.id && e.brand_id === source.brand_id,
    ),
  );
  let targetId = $state<number | null>(null);
  let usage = $state('');
  let error = $state('');

  onMount(() => {
    void api.refdata
      .usage({ kind: source.kind, id: source.id })
      .then((u) => (usage = usageText(u)))
      .catch((e) => (error = errorText(e)));
  });

  function choose(): void {
    const target = targets.find((e) => e.id === targetId);
    if (target) onchoose(target);
    else error = t('refdata.targetRequired');
  }
</script>

<Modal
  label={t('refdata.merge', { name: source.name })}
  width={460}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'f5', handler: choose, legend: 'legend.merge' },
  ]}
>
  <form
    class="dialog-body"
    onsubmit={(e) => {
      e.preventDefault();
      choose();
    }}
  >
    <h2>{t('refdata.merge', { name: source.name })}</h2>
    <p class="muted">{usage}</p>
    <label>
      <span class="th">{t('refdata.target')}</span>
      <select class="input" data-autofocus bind:value={targetId}>
        <option value={null}>—</option>
        {#each targets as e (e.id)}<option value={e.id}>{e.name}</option>{/each}
      </select>
    </label>
    <p class="error" role="alert">{error}</p>
    <div class="buttons">
      <button type="button" class="btn" onclick={onclose}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button type="submit" class="btn btn-primary">{t('legend.merge')} <kbd>F5</kbd></button>
    </div>
  </form>
</Modal>

<style>
  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  h2 {
    font-size: 17px;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .buttons {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
</style>
