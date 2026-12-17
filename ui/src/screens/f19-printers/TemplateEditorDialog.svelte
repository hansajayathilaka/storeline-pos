<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { DocumentTemplate, TemplateShowFlag } from '../../lib/api/contract/p1';
  import Modal from '../../lib/components/Modal.svelte';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import { t } from '../../lib/i18n';
  import {
    COLUMN_CHOICES,
    SHOW_FLAGS,
    TEMPLATE_DOC_TYPES,
    type TemplateForm,
    type TemplateKind,
    formFromTemplate,
    formProblems,
    kindHasLines,
    sourceFromForm,
  } from './printers.template';

  interface Props {
    templates: DocumentTemplate[];
    /** The template to open on; null opens a new one. */
    initialId: number | null;
    onsaved: (template: DocumentTemplate) => void;
    onclose: () => void;
  }
  let { templates, initialId, onsaved, onclose }: Props = $props();

  const KINDS: TemplateKind[] = ['DOT_MATRIX', 'THERMAL', 'A4', 'A5'];

  let editingId = $state<number | null>(untrack(() => initialId));
  let form = $state<TemplateForm>(
    untrack(() => {
      const tpl = templates.find((x) => x.id === initialId) ?? null;
      return formFromTemplate(tpl, 'SALES_INVOICE', 'DOT_MATRIX');
    }),
  );
  let advanced = $state(false);
  let sourceText = $state('');
  let attempted = $state(false);
  let error = $state('');
  let saving = $state(false);

  const editing = $derived(editingId !== null);
  const problems = $derived(attempted ? formProblems(form) : []);
  const linesShown = $derived(kindHasLines(form.printer_kind));

  function open(id: number | null): void {
    editingId = id;
    const tpl = id === null ? null : (templates.find((x) => x.id === id) ?? null);
    form = formFromTemplate(tpl, 'SALES_INVOICE', 'DOT_MATRIX');
    sourceText = JSON.stringify(sourceFromForm(form), null, 2);
    attempted = false;
    error = '';
  }

  function kindLabel(kind: TemplateKind): string {
    return t(`printers.kind.${kind}`);
  }

  /** The options to save: the form, or the advanced JSON when the advanced editor is on. */
  function optionsToSave():
    { ok: true; source: ReturnType<typeof sourceFromForm> } | { ok: false } {
    if (!advanced) return { ok: true, source: sourceFromForm(form) };
    try {
      const parsed = JSON.parse(sourceText) as ReturnType<typeof sourceFromForm>;
      if (typeof parsed !== 'object' || parsed === null || Array.isArray(parsed)) {
        error = t('printers.tpl.sourceNotObject');
        return { ok: false };
      }
      return { ok: true, source: parsed };
    } catch {
      error = t('printers.tpl.sourceNotJson');
      return { ok: false };
    }
  }

  async function save(): Promise<void> {
    attempted = true;
    error = '';
    if (formProblems(form).length > 0) return;
    const options = optionsToSave();
    if (!options.ok) return;
    saving = true;
    try {
      const saved = await api.printers.saveTemplate({
        id: editingId,
        doc_type: form.doc_type,
        printer_kind: form.printer_kind,
        name: form.name.trim(),
        source: options.source,
        is_default: form.is_default,
      });
      editingId = saved.id;
      onsaved(saved);
    } catch (e) {
      error = isApiError(e) ? e.message : t('common.loadFailed');
    } finally {
      saving = false;
    }
  }

  function toggle(flag: TemplateShowFlag, on: boolean): void {
    form.show[flag] = on;
  }
</script>

<Modal
  label={t('printers.tpl.title')}
  onbackdrop={onclose}
  width={600}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.close' },
    { keys: 'ctrl+enter', handler: () => void save(), legend: 'common.save' },
    { keys: 'alt+n', handler: () => open(null), legend: 'printers.tpl.new' },
  ]}
>
  <form class="dialog" onsubmit={(e) => (e.preventDefault(), void save())}>
    <div class="row">
      <label class="grow">
        <span class="th">{t('printers.tpl.template')}</span>
        <select
          class="input"
          aria-label={t('printers.tpl.template')}
          value={editingId ?? ''}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            open(v === '' ? null : Number(v));
          }}
        >
          {#each templates as tpl (tpl.id)}
            <option value={tpl.id}>{tpl.name} · v{tpl.version}</option>
          {/each}
          <option value="">{t('printers.tpl.newOption')}</option>
        </select>
      </label>
      <button type="button" class="btn" onclick={() => open(null)}>
        {t('printers.tpl.new')} <kbd>Alt+N</kbd>
      </button>
    </div>

    <div class="row">
      <label class="grow">
        <span class="th">{t('printers.tpl.name')}</span>
        <input
          class="input"
          aria-label={t('printers.tpl.name')}
          bind:value={form.name}
          maxlength="60"
        />
      </label>
      <label>
        <span class="th">{t('printers.tpl.documentType')}</span>
        <select
          class="input"
          aria-label={t('printers.tpl.documentType')}
          bind:value={form.doc_type}
          disabled={editing}
        >
          {#each TEMPLATE_DOC_TYPES as doc (doc)}
            <option value={doc}>{t(`printers.doc.${doc}`)}</option>
          {/each}
        </select>
      </label>
      <label>
        <span class="th">{t('printers.kind')}</span>
        <select
          class="input"
          aria-label={t('printers.kind')}
          bind:value={form.printer_kind}
          disabled={editing}
        >
          {#each KINDS as kind (kind)}
            <option value={kind}>{kindLabel(kind)}</option>
          {/each}
        </select>
      </label>
    </div>
    {#each problems.filter((p) => p.field === 'name') as p (p.key)}
      <p class="field-error" role="alert">{t(p.key)}</p>
    {/each}

    <div class="row">
      <label>
        <span class="th">{t('printers.tpl.columns')}</span>
        <select
          class="input"
          aria-label={t('printers.tpl.columns')}
          value={form.columns ?? ''}
          onchange={(e) => {
            const v = (e.currentTarget as HTMLSelectElement).value;
            form.columns = v === '' ? null : Number(v);
          }}
        >
          <option value="">{t('printers.tpl.layoutDefault')}</option>
          {#each COLUMN_CHOICES[form.printer_kind] as c (c)}
            <option value={c}>{c}</option>
          {/each}
        </select>
      </label>
      {#if linesShown}
        <label>
          <span class="th">{t('printers.tpl.lines')}</span>
          <input
            class="input num"
            type="number"
            min="10"
            max="80"
            aria-label={t('printers.tpl.lines')}
            value={form.lines_per_page ?? ''}
            placeholder={t('printers.tpl.layoutDefault')}
            oninput={(e) => {
              const v = (e.currentTarget as HTMLInputElement).value;
              form.lines_per_page = v === '' ? null : Number(v);
            }}
          />
        </label>
      {/if}
      <label class="check">
        <input type="checkbox" bind:checked={form.is_default} />
        <span>{t('printers.tpl.default')}</span>
      </label>
    </div>
    {#each problems.filter((p) => p.field === 'columns' || p.field === 'lines_per_page') as p (p.key)}
      <p class="field-error" role="alert">{t(p.key)}</p>
    {/each}

    <label>
      <span class="th">{t('printers.tpl.footer')}</span>
      <input
        class="input"
        aria-label={t('printers.tpl.footer')}
        bind:value={form.footer}
        maxlength="200"
      />
    </label>
    {#each problems.filter((p) => p.field === 'footer') as p (p.key)}
      <p class="field-error" role="alert">{t(p.key)}</p>
    {/each}

    <fieldset class="show">
      <legend class="th">{t('printers.tpl.show')}</legend>
      {#each SHOW_FLAGS as flag (flag)}
        <label class="check">
          <input
            type="checkbox"
            checked={form.show[flag]}
            onchange={(e) => toggle(flag, (e.currentTarget as HTMLInputElement).checked)}
          />
          <span>{t(`printers.tpl.flag.${flag}`)}</span>
        </label>
      {/each}
    </fieldset>

    <label class="check">
      <input type="checkbox" bind:checked={advanced} />
      <span>{t('printers.tpl.advanced')}</span>
    </label>
    {#if advanced}
      <label>
        <span class="th">{t('printers.tpl.source')}</span>
        <textarea
          class="input mono"
          rows="6"
          aria-label={t('printers.tpl.source')}
          bind:value={sourceText}></textarea>
      </label>
      <p class="muted hint">{t('printers.tpl.sourceHint')}</p>
    {/if}

    <p class="muted hint">{t('printers.tpl.versionHint')}</p>
    <ErrorPanel message={error} />
  </form>

  <div class="foot">
    <button class="btn" type="button" onclick={onclose}>{t('common.cancel')} <kbd>Esc</kbd></button>
    <button class="btn btn-primary" type="button" disabled={saving} onclick={() => void save()}>
      {saving ? t('common.wait') : t('common.save')} <kbd>Ctrl+Enter</kbd>
    </button>
  </div>
</Modal>

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  .row {
    display: flex;
    align-items: flex-end;
    gap: var(--sp-2);
    flex-wrap: wrap;
  }
  .grow {
    flex: 1;
    min-width: 0;
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
  }
  .check {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-1);
  }
  .show {
    display: flex;
    flex-wrap: wrap;
    gap: var(--sp-2);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    padding: var(--sp-2);
  }
  .field-error {
    color: var(--danger);
    font-size: var(--fs-xs);
    margin: 0;
  }
  .num {
    width: 90px;
  }
  .foot {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
    margin-top: var(--sp-3);
  }
  .hint {
    font-size: var(--fs-xs);
    margin: 0;
  }
</style>
