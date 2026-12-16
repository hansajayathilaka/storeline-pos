<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { LabelTemplate, LabelTemplateKind } from '../../lib/api/types';
  import Modal from '../../lib/components/Modal.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';
  import {
    LABEL_FIELDS,
    type LabelField,
    type TemplateForm,
    formFromTemplate,
    formProblems,
    kindHasPositions,
    layoutFromForm,
  } from './labels.template';

  interface Props {
    templates: LabelTemplate[];
    /** The template to open on; null opens a new one. */
    initialId: number | null;
    onsaved: (template: LabelTemplate) => void;
    onclose: () => void;
  }
  let { templates, initialId, onsaved, onclose }: Props = $props();

  const KINDS: LabelTemplateKind[] = ['DOT_MATRIX', 'A4_SHEET', 'THERMAL'];

  /** The template being edited (null for a new one) and its form. */
  let editingId = $state<number | null>(untrack(() => initialId));
  let form = $state<TemplateForm>(
    untrack(() =>
      formFromTemplate(templates.find((tpl) => tpl.id === initialId) ?? null, 'DOT_MATRIX'),
    ),
  );
  /** The checks run on the first save; after that the list follows the form. */
  let attempted = $state(false);
  let error = $state('');
  let saving = $state(false);

  const editing = $derived(editingId !== null);
  const problems = $derived(attempted ? formProblems(form).map((p) => t(p.key)) : []);

  function open(id: number | null): void {
    editingId = id;
    const tpl = id === null ? null : (templates.find((x) => x.id === id) ?? null);
    form = formFromTemplate(tpl, 'DOT_MATRIX');
    attempted = false;
    error = '';
  }

  function toggleField(field: LabelField, on: boolean): void {
    form.fields = on
      ? LABEL_FIELDS.filter((f) => f === field || form.fields.includes(f))
      : form.fields.filter((f) => f !== field);
  }

  async function save(): Promise<void> {
    attempted = true;
    if (formProblems(form).length > 0) return;
    saving = true;
    error = '';
    try {
      const saved = await api.labels.saveTemplate({
        id: editingId,
        name: form.name.trim(),
        kind: form.kind,
        layout: layoutFromForm(form),
        is_default: form.is_default,
      });
      onsaved(saved);
      editingId = saved.id;
    } catch (e) {
      error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      saving = false;
    }
  }

  const kindLabel = (k: LabelTemplateKind): string =>
    k === 'DOT_MATRIX'
      ? t('labels.tpl.kindDot')
      : k === 'A4_SHEET'
        ? t('labels.tpl.kindA4')
        : t('labels.tpl.kindThermal');
</script>

<Modal
  label={t('labels.tpl.title')}
  onbackdrop={onclose}
  width={560}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.close' },
    { keys: 'ctrl+enter', handler: () => void save(), legend: 'common.save' },
    { keys: 'alt+n', handler: () => open(null), legend: 'labels.tpl.new' },
  ]}
>
  <form class="dialog" onsubmit={(e) => (e.preventDefault(), void save())}>
    <div class="row">
      <label class="grow">
        <span class="th">{t('labels.tpl.template')}</span>
        <select
          class="input"
          aria-label={t('labels.tpl.template')}
          value={editingId ?? ''}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            open(v === '' ? null : Number(v));
          }}
        >
          {#each templates as tpl (tpl.id)}
            <option value={tpl.id}>{tpl.name}</option>
          {/each}
          <option value="">{t('labels.tpl.newOption')}</option>
        </select>
      </label>
      <button type="button" class="btn" onclick={() => open(null)}>
        {t('labels.tpl.new')} <kbd>Alt+N</kbd>
      </button>
    </div>

    <div class="row">
      <label class="grow">
        <span class="th">{t('labels.tpl.name')}</span>
        <input
          class="input"
          aria-label={t('labels.tpl.name')}
          bind:value={form.name}
          maxlength="80"
        />
      </label>
      <label>
        <span class="th">{t('labels.tpl.kind')}</span>
        <select
          class="input"
          aria-label={t('labels.tpl.kind')}
          bind:value={form.kind}
          disabled={editing}
        >
          {#each KINDS as k (k)}
            <option value={k}>{kindLabel(k)}</option>
          {/each}
        </select>
      </label>
    </div>

    <label class="check">
      <input type="checkbox" bind:checked={form.is_default} />
      {t('labels.tpl.default')}
    </label>

    {#if form.kind === 'DOT_MATRIX'}
      <div class="grid">
        <label>
          <span class="th">{t('labels.tpl.tagsAcross')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="20"
            aria-label={t('labels.tpl.tagsAcross')}
            bind:value={form.tagsAcross}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.positions')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="500"
            aria-label={t('labels.tpl.positions')}
            bind:value={form.positionsPerSheet}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.tagWidth')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="80"
            aria-label={t('labels.tpl.tagWidth')}
            bind:value={form.tagWidth}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.printerColumns')}</span>
          <input
            class="input mono"
            type="number"
            min="40"
            max="200"
            aria-label={t('labels.tpl.printerColumns')}
            bind:value={form.printerColumns}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.rowPitch')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="20"
            aria-label={t('labels.tpl.rowPitch')}
            bind:value={form.rowPitchLines}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.topMargin')}</span>
          <input
            class="input mono"
            type="number"
            min="0"
            max="20"
            aria-label={t('labels.tpl.topMargin')}
            bind:value={form.topMarginLines}
          />
        </label>
      </div>
      <p class="muted hint">{t('labels.tpl.dotHint')}</p>
    {:else if form.kind === 'A4_SHEET'}
      <div class="grid">
        <label>
          <span class="th">{t('labels.tpl.rows')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="20"
            aria-label={t('labels.tpl.rows')}
            bind:value={form.rows}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.columns')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="10"
            aria-label={t('labels.tpl.columns')}
            bind:value={form.columns}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.labelWidth')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="210"
            aria-label={t('labels.tpl.labelWidth')}
            bind:value={form.labelWidthMm}
          />
        </label>
        <label>
          <span class="th">{t('labels.tpl.labelHeight')}</span>
          <input
            class="input mono"
            type="number"
            min="1"
            max="297"
            aria-label={t('labels.tpl.labelHeight')}
            bind:value={form.labelHeightMm}
          />
        </label>
      </div>
      <fieldset class="margins">
        <legend class="th">{t('labels.tpl.margins')}</legend>
        {#each [t('labels.tpl.top'), t('labels.tpl.right'), t('labels.tpl.bottom'), t('labels.tpl.left')] as side, i (i)}
          <label>
            <span class="muted">{side}</span>
            <input
              class="input mono"
              type="number"
              min="0"
              max="100"
              aria-label={`${side} ${t('labels.tpl.marginMm')}`}
              bind:value={form.margins[i]}
            />
          </label>
        {/each}
      </fieldset>
    {:else}
      <div class="grid">
        <label>
          <span class="th">{t('labels.tpl.widthChars')}</span>
          <input
            class="input mono"
            type="number"
            min="20"
            max="80"
            aria-label={t('labels.tpl.widthChars')}
            bind:value={form.widthChars}
          />
        </label>
      </div>
    {/if}

    {#if form.kind !== 'DOT_MATRIX'}
      <fieldset class="fields">
        <legend class="th">{t('labels.tpl.fields')}</legend>
        {#each LABEL_FIELDS as field (field)}
          <label class="check">
            <input
              type="checkbox"
              aria-label={t(`labels.tpl.field.${field}`)}
              checked={form.fields.includes(field)}
              onchange={(e) => toggleField(field, e.currentTarget.checked)}
            />
            {t(`labels.tpl.field.${field}`)}
          </label>
        {/each}
        <p class="muted hint">{t('labels.tpl.barcodeHint')}</p>
      </fieldset>
    {/if}

    <p class="muted hint">
      {kindHasPositions(form.kind) ? t('labels.tpl.positionsHint') : t('labels.tpl.rollHint')}
    </p>
    {#if problems.length > 0}
      <ul class="problems" role="alert">
        {#each problems as message (message)}
          <li>{message}</li>
        {/each}
      </ul>
    {/if}
    <ErrorPanel message={error} />
    <div class="actions">
      <button type="button" class="btn" onclick={onclose}>
        {t('common.close')} <kbd>Esc</kbd>
      </button>
      <button type="submit" class="btn btn-primary" disabled={saving}>
        {saving ? t('common.wait') : t('common.save')} <kbd>Ctrl+Enter</kbd>
      </button>
    </div>
  </form>
</Modal>

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
    max-height: 70vh;
    overflow: auto;
  }
  .row {
    display: flex;
    gap: var(--sp-2);
    align-items: flex-end;
  }
  .grid {
    display: grid;
    grid-template-columns: repeat(3, minmax(0, 1fr));
    gap: var(--sp-2) var(--sp-3);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  label.grow {
    flex: 1;
  }
  label.check {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-2);
  }
  fieldset {
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: var(--sp-2) var(--sp-3);
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2) var(--sp-3);
  }
  .margins label,
  .fields label {
    min-width: 96px;
  }
  .problems {
    margin: 0;
    padding-left: var(--sp-4);
    color: var(--danger, #b42318);
    font-size: var(--fs-xs);
  }
  .hint {
    font-size: var(--fs-xs);
    margin: 0;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
