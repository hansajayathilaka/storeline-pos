<script lang="ts">
  // A small record form in a dialog: fields from a list, F5 to save, Esc to cancel, Enter to the next
  // field. Backend field errors go to the field; backend warnings are shown and accepted with
  // Ctrl+Enter, which sends the same request again with the accepted keys (CLAUDE.md rule 8).
  import { tick, untrack, type Snippet } from 'svelte';
  import { isApiError } from '../api/transport';
  import type { FieldError, Warning } from '../api/types';
  import { t } from '../i18n';
  import { session } from '../session/session.svelte';
  import { newRequestId } from '../util/requestId';
  import DateInput from './DateInput.svelte';
  import { inputsReady } from './inputGuard';
  import ErrorPanel from './ErrorPanel.svelte';
  import Modal from './Modal.svelte';
  import MoneyInput from './MoneyInput.svelte';
  import PercentInput from './PercentInput.svelte';
  import WarningBanner from './WarningBanner.svelte';
  import {
    firstMissing,
    initialValues,
    type FormField,
    type FormSubmit,
    type FormValue,
    type FormValues,
  } from './form';

  interface Props {
    title: string;
    fields: FormField[];
    initial?: FormValues;
    intro?: string;
    submitLabel?: string;
    width?: number;
    /** Throws the backend error for the dialog to show; closes the dialog itself on success. */
    onsubmit: (form: FormSubmit) => Promise<void>;
    onclose: () => void;
    /** Shown under the fields, with the current values. */
    extra?: Snippet<[FormValues]>;
  }
  let {
    title,
    fields,
    initial = {},
    intro,
    submitLabel,
    width = 640,
    onsubmit,
    onclose,
    extra,
  }: Props = $props();

  const requestId = newRequestId();
  let values = $state<FormValues>(untrack(() => initialValues(fields, initial)));
  let error = $state('');
  let fieldErrors = $state.raw<FieldError[]>([]);
  let warnings = $state.raw<Warning[]>([]);
  let busy = $state(false);
  let body: HTMLDivElement | undefined = $state();

  const shown = $derived(fields.filter((f) => !f.when || f.when(values)));
  const firstOpen = $derived(shown.find((f) => !f.disabled)?.name);
  /** Errors of fields the form does not show go to the panel. */
  const otherErrors = $derived(
    fieldErrors.filter((e) => !shown.some((f) => f.name === String(e.field ?? ''))),
  );

  function set(name: string, value: FormValue): void {
    values[name] = value;
    // A changed form is a new question: warnings accepted before do not carry over.
    warnings = [];
  }

  function errorOf(name: string): string | undefined {
    return fieldErrors.find((e) => e.field === name)?.message;
  }

  function focusField(name: string): void {
    body
      ?.querySelector<HTMLElement>(`[data-field="${name}"] :is(input, select, textarea)`)
      ?.focus();
  }

  /** Enter goes to the next field, and from the last field to the Save button. */
  function next(name: string): void {
    const i = shown.findIndex((f) => f.name === name);
    const after = shown.slice(i + 1).find((f) => !f.disabled);
    if (after) focusField(after.name);
    else body?.querySelector<HTMLElement>('[data-save]')?.focus();
  }

  function onEnter(e: KeyboardEvent, name: string): void {
    if (e.key !== 'Enter' || e.ctrlKey) return;
    e.preventDefault();
    next(name);
  }

  async function save(acknowledged: string[] = []): Promise<void> {
    if (busy) return;
    // Takes in what was typed. A field that cannot be read stops the save and keeps the focus.
    if (!inputsReady(body)) {
      fieldErrors = [];
      error = '';
      return;
    }
    // Taking in a date can change the form: warnings about the old values are then not accepted.
    if (warnings.length === 0) acknowledged = [];
    fieldErrors = [];
    error = '';
    const missing = firstMissing(fields, values);
    if (missing) {
      fieldErrors = [
        {
          field: missing.name,
          code: 'REQUIRED',
          message: t('form.required', { field: missing.label }),
        },
      ];
      await tick();
      focusField(missing.name);
      return;
    }
    busy = true;
    try {
      await onsubmit({ values: { ...values }, requestId, acknowledged });
    } catch (e) {
      await show(e);
    } finally {
      busy = false;
    }
  }

  async function show(e: unknown): Promise<void> {
    if (!isApiError(e)) {
      error = t('form.failed');
      return;
    }
    const found = e.details?.warnings;
    if (Array.isArray(found) && found.length > 0) {
      warnings = found as Warning[];
      return;
    }
    warnings = [];
    const list = e.details?.errors;
    fieldErrors = Array.isArray(list) ? (list as FieldError[]) : [];
    // One message is enough: the panel stays empty when every problem stands at its field.
    const allShown =
      fieldErrors.length > 0 && fieldErrors.every((x) => shown.some((f) => f.name === x.field));
    error = allShown ? '' : e.message;
    await tick();
    const first = fieldErrors.find((x) => shown.some((f) => f.name === x.field));
    if (first?.field) focusField(first.field);
  }

  function accept(): void {
    if (warnings.length > 0) void save(warnings.map((w) => w.key));
  }
</script>

<Modal
  label={title}
  {width}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel', allowInInput: true },
    { keys: 'f5', handler: () => void save(), legend: 'legend.save' },
    { keys: 'ctrl+enter', handler: accept, when: () => warnings.length > 0, allowInInput: true },
  ]}
>
  <div class="form" bind:this={body}>
    <h2>{title}</h2>
    {#if intro}<p class="muted">{intro}</p>{/if}
    <ErrorPanel message={error} errors={otherErrors} />
    <WarningBanner {warnings} onacknowledge={accept} />
    <div class="fields">
      {#each shown as f (f.name)}
        {@const bad = errorOf(f.name)}
        <div class="field" class:wide={f.wide || f.type === 'textarea'} data-field={f.name}>
          {#if f.type === 'check'}
            <label class="check">
              <input
                type="checkbox"
                checked={values[f.name] === true}
                disabled={f.disabled}
                onchange={(e) => set(f.name, e.currentTarget.checked)}
                onkeydown={(e) => onEnter(e, f.name)}
              />
              {f.label}
            </label>
          {:else}
            <span class="th">{f.label}{f.required ? ' *' : ''}</span>
            {#if f.type === 'money'}
              <MoneyInput
                label={f.label}
                value={Number(values[f.name])}
                disabled={f.disabled}
                onchange={(v) => set(f.name, v)}
                onenter={() => next(f.name)}
              />
            {:else if f.type === 'pct'}
              <PercentInput
                label={f.label}
                value={Number(values[f.name])}
                disabled={f.disabled}
                onchange={(v) => set(f.name, v)}
                onenter={() => next(f.name)}
              />
            {:else if f.type === 'date'}
              <DateInput
                label={f.label}
                value={String(values[f.name])}
                businessDate={session.businessDate}
                allowFuture={f.allowFuture}
                allowEmpty={!f.required}
                disabled={f.disabled}
                onchange={(v) => set(f.name, v)}
                onenter={() => next(f.name)}
              />
            {:else if f.type === 'select'}
              <select
                class="input"
                aria-label={f.label}
                value={String(values[f.name])}
                disabled={f.disabled}
                data-autofocus={f.name === firstOpen ? '' : undefined}
                onchange={(e) => set(f.name, e.currentTarget.value)}
                onkeydown={(e) => onEnter(e, f.name)}
              >
                {#each f.options ?? [] as o (o.value)}
                  <option value={o.value}>{o.label}</option>
                {/each}
              </select>
            {:else if f.type === 'textarea'}
              <textarea
                class="input"
                aria-label={f.label}
                rows="2"
                maxlength={f.maxlength}
                disabled={f.disabled}
                value={String(values[f.name])}
                oninput={(e) => set(f.name, e.currentTarget.value)}></textarea>
            {:else}
              <input
                class="input"
                class:num={f.type === 'int'}
                type={f.type === 'int' ? 'number' : f.type === 'password' ? 'password' : 'text'}
                min={f.type === 'int' ? 0 : undefined}
                autocomplete={f.type === 'password' ? 'new-password' : 'off'}
                aria-label={f.label}
                aria-invalid={bad ? 'true' : undefined}
                maxlength={f.maxlength}
                disabled={f.disabled}
                data-autofocus={f.name === firstOpen ? '' : undefined}
                value={values[f.name]}
                oninput={(e) => {
                  const raw = e.currentTarget.value;
                  if (f.type === 'int') set(f.name, Math.max(0, Math.trunc(Number(raw) || 0)));
                  else set(f.name, f.upper ? raw.toUpperCase() : raw);
                }}
                onkeydown={(e) => onEnter(e, f.name)}
              />
            {/if}
          {/if}
          {#if f.hint}<span class="muted hint">{f.hint}</span>{/if}
          {#if bad}<span class="bad" role="alert">{bad}</span>{/if}
        </div>
      {/each}
    </div>
    {#if extra}{@render extra(values)}{/if}
    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>
        {t('legend.cancel')} <kbd>Esc</kbd>
      </button>
      <button
        class="btn btn-primary"
        type="button"
        data-save
        disabled={busy}
        onclick={() => void save()}
      >
        {busy ? t('common.wait') : (submitLabel ?? t('common.save'))} <kbd>F5</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: 12px;
    padding: 16px;
    overflow: auto;
  }
  h2 {
    margin: 0;
  }
  .fields {
    display: grid;
    grid-template-columns: repeat(2, minmax(0, 1fr));
    gap: 10px 14px;
  }
  .field {
    display: flex;
    flex-direction: column;
    gap: 3px;
  }
  .wide {
    grid-column: 1 / -1;
  }
  .check {
    display: flex;
    align-items: center;
    gap: 8px;
    padding-top: 16px;
  }
  .hint {
    font-size: 12px;
  }
  .bad {
    color: var(--danger);
    font-size: 12px;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
