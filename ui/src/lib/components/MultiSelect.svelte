<script lang="ts">
  import { tick } from 'svelte';
  import { t } from '../i18n';

  export interface MultiOption {
    value: string;
    label: string;
  }

  interface Props {
    label: string;
    options: MultiOption[];
    selected: string[];
    disabled?: boolean;
    /** Highlighted value added (not selected yet) or removed (selected). */
    ontoggle: (value: string) => void;
  }
  let { label, options, selected, disabled = false, ontoggle }: Props = $props();

  const listId = $props.id();
  let query = $state('');
  let open = $state(false);
  let cursor = $state(0);
  let listEl: HTMLElement | undefined = $state();

  const matches = $derived(
    options.filter((o) => o.label.toLowerCase().includes(query.trim().toLowerCase())),
  );
  const at = $derived(Math.max(0, Math.min(cursor, matches.length - 1)));
  const chips = $derived(
    selected.map((value) => ({
      value,
      label: options.find((o) => o.value === value)?.label ?? value,
    })),
  );

  async function move(to: number): Promise<void> {
    cursor = Math.max(0, Math.min(matches.length - 1, to));
    await tick();
    listEl?.querySelector<HTMLElement>('.cur')?.scrollIntoView?.({ block: 'nearest' });
  }

  function close(): void {
    open = false;
    query = '';
    cursor = 0;
  }

  /** Keys handled here are marked, so the screen's shortcuts do not also act on them. */
  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      e.preventDefault();
      if (open) void move(at + (e.key === 'ArrowDown' ? 1 : -1));
      else open = true;
    } else if (e.key === 'Enter') {
      e.preventDefault();
      const option = open ? matches[at] : undefined;
      if (option) ontoggle(option.value);
      else open = true;
    } else if (e.key === 'Escape' && open) {
      e.preventDefault();
      e.stopPropagation();
      close();
    } else if (e.key === 'Backspace' && query === '') {
      const last = selected.at(-1);
      if (last !== undefined) ontoggle(last);
    }
  }
</script>

<div class="multi">
  <div class="field input" class:disabled>
    {#each chips as chip (chip.value)}
      <span class="chip">
        {chip.label}
        {#if !disabled}
          <button
            type="button"
            tabindex="-1"
            aria-label={t('multiSelect.remove', { name: chip.label })}
            onclick={() => ontoggle(chip.value)}
          >
            ×
          </button>
        {/if}
      </span>
    {/each}
    <input
      role="combobox"
      aria-label={label}
      aria-expanded={open}
      aria-controls={listId}
      aria-activedescendant={open && matches[at] ? `${listId}-${at}` : undefined}
      autocomplete="off"
      {disabled}
      bind:value={query}
      oninput={() => {
        open = true;
        cursor = 0;
      }}
      onclick={() => (open = true)}
      onblur={close}
      {onkeydown}
    />
  </div>
  {#if open}
    <ul
      id={listId}
      role="listbox"
      aria-label={label}
      aria-multiselectable="true"
      bind:this={listEl}
    >
      {#each matches as o, i (o.value)}
        <!-- svelte-ignore a11y_click_events_have_key_events (the input owns the keys) -->
        <li
          id={`${listId}-${i}`}
          role="option"
          aria-selected={selected.includes(o.value)}
          class:cur={i === at}
          onmousedown={(e) => e.preventDefault()}
          onclick={() => ontoggle(o.value)}
        >
          <span class="tick">{selected.includes(o.value) ? '✓' : ''}</span>{o.label}
        </li>
      {:else}
        <li class="none">{t('multiSelect.none')}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .field {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px;
    height: auto;
    min-height: var(--input-h);
  }
  .field:focus-within {
    outline: 2px solid var(--focus);
  }
  .field input {
    flex: 1;
    min-width: 80px;
    border: 0;
    outline: 0;
    background: transparent;
    color: inherit;
    font: inherit;
  }
  .chip {
    display: inline-flex;
    align-items: center;
    gap: 4px;
    padding: 0 6px;
    border: 1px solid var(--border);
    border-radius: 3px;
    background: var(--surface-2);
    font-size: var(--fs-small);
  }
  .chip button {
    border: 0;
    background: transparent;
    color: inherit;
    cursor: pointer;
  }
  ul {
    max-height: 180px;
    margin: 2px 0 0;
    padding: 0;
    overflow: auto;
    list-style: none;
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    background: var(--surface);
  }
  li {
    display: flex;
    gap: var(--sp-2);
    padding: 2px var(--sp-2);
    cursor: pointer;
  }
  li.cur {
    background: var(--focus-fill);
  }
  .tick {
    width: 1em;
  }
  .none {
    color: var(--text-muted);
  }
</style>
