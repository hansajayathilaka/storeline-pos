<script module lang="ts">
  export interface LookupOption {
    id: number;
    code: string;
    description: string;
    meta?: string;
    on_hand?: number;
    price?: number;
  }
</script>

<script lang="ts">
  import { tick } from 'svelte';
  import { formatMoney, formatQty } from '../format';
  import { t } from '../i18n';

  interface Props {
    label: string;
    placeholder?: string;
    search: (query: string) => Promise<LookupOption[]>;
    onpick: (option: LookupOption) => void;
    onfull?: () => void;
    testid?: string;
  }
  let { label, placeholder = '', search, onpick, onfull, testid }: Props = $props();

  let query = $state('');
  let options = $state.raw<LookupOption[]>([]);
  let open = $state(false);
  let index = $state(0);
  let loading = $state(false);
  let inputEl: HTMLInputElement | undefined = $state();
  let listEl: HTMLElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;

  export function focus(): void {
    inputEl?.focus();
    inputEl?.select();
  }

  /** Drops the list and every search still on its way: they belong to text that is gone. */
  function reset(): void {
    clearTimeout(timer);
    seq += 1;
    options = [];
    open = false;
    index = 0;
    loading = false;
  }

  async function showOptions(q: string): Promise<void> {
    const mine = ++seq;
    loading = true;
    let found: LookupOption[] = [];
    try {
      found = await search(q);
    } catch {
      // No list; Enter searches again.
    }
    if (mine !== seq) return;
    options = found.slice(0, 20);
    index = 0;
    open = options.length > 0;
    loading = false;
  }

  function schedule(): void {
    // The list shown is for the text before this key: Enter must not pick from it.
    reset();
    const q = query.trim();
    if (q === '') return;
    loading = true;
    timer = setTimeout(() => void showOptions(q), 150);
  }

  function pick(option: LookupOption | undefined): void {
    if (!option) return;
    query = '';
    reset();
    onpick(option);
  }

  async function submit(): Promise<void> {
    if (open) {
      pick(options[index]);
      return;
    }
    const typed = query;
    const q = typed.trim();
    if (q === '') return;
    // Cleared at once, so a scanner's next code starts in an empty field.
    query = '';
    reset();
    let found: LookupOption[] = [];
    try {
      found = await search(q);
    } catch {
      // The text comes back below, to try again.
    }
    const hit = found.find((o) => o.code.toUpperCase() === q.toUpperCase()) ?? found[0];
    if (hit) onpick(hit);
    else if (query === '') query = typed;
  }

  function onkeydown(e: KeyboardEvent): void {
    if (e.key === 'Enter') {
      e.preventDefault();
      void submit();
    } else if (e.key === 'ArrowDown') {
      e.preventDefault();
      if (!open && query.trim() !== '') {
        clearTimeout(timer);
        void showOptions(query.trim());
        return;
      }
      if (options.length > 0) index = (index + 1) % options.length;
      void scrollSelected();
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      if (options.length > 0) index = (index - 1 + options.length) % options.length;
      void scrollSelected();
    } else if (e.key === 'PageDown') {
      e.preventDefault();
      if (options.length > 0) index = Math.min(options.length - 1, index + 10);
    } else if (e.key === 'PageUp') {
      e.preventDefault();
      if (options.length > 0) index = Math.max(0, index - 10);
    } else if (e.key === 'Escape') {
      e.preventDefault();
      if (open) {
        open = false;
      } else {
        query = '';
        options = [];
      }
    } else if (e.key === 'F10') {
      e.preventDefault();
      onfull?.();
    }
  }

  async function scrollSelected(): Promise<void> {
    await tick();
    listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' });
  }
</script>

<div class="lookup">
  <input
    bind:this={inputEl}
    class="input mono"
    data-testid={testid}
    role="combobox"
    aria-label={label}
    aria-expanded={open}
    aria-controls="lookup-list"
    aria-activedescendant={open ? `lookup-${index}` : undefined}
    autocomplete="off"
    spellcheck="false"
    {placeholder}
    bind:value={query}
    oninput={schedule}
    {onkeydown}
    onblur={() => setTimeout(() => (open = false), 150)}
  />
  {#if loading}<span class="spin" aria-hidden="true"></span>{/if}
  {#if open}
    <ul id="lookup-list" bind:this={listEl} class="list" role="listbox" aria-label={label}>
      {#each options as o, i (o.id)}
        <li
          id="lookup-{i}"
          role="option"
          aria-selected={i === index}
          class:sel={i === index}
          onmousedown={(e) => {
            e.preventDefault();
            pick(o);
          }}
        >
          <span class="code mono">{o.code}</span>
          <span class="desc">{o.description}</span>
          {#if o.meta}<span class="meta">{o.meta}</span>{/if}
          {#if o.on_hand !== undefined}
            <span class="qty num">{formatQty(o.on_hand)}</span>
          {/if}
          {#if o.price !== undefined}
            <span class="price num">{formatMoney(o.price)}</span>
          {/if}
        </li>
      {:else}
        <li class="empty">{t('lookup.empty')}</li>
      {/each}
    </ul>
  {/if}
</div>

<style>
  .lookup {
    position: relative;
    min-width: 0;
  }
  .list {
    position: absolute;
    left: 0;
    top: calc(100% + 2px);
    z-index: 30;
    width: max(min(calc(620px * var(--fs-scale)), 75vw), 100%);
    max-height: calc(300px * var(--fs-scale));
    overflow-y: auto;
    margin: 0;
    padding: var(--sp-1) 0;
    list-style: none;
    background: var(--surface);
    border: 1px solid var(--border-strong);
    border-radius: var(--radius);
    box-shadow: var(--shadow-pop);
  }
  li {
    display: grid;
    grid-template-columns: calc(130px * var(--fs-scale)) 1fr auto auto auto;
    gap: var(--sp-2);
    align-items: center;
    min-height: 28px;
    padding: 2px var(--sp-3);
    cursor: pointer;
    font-size: var(--fs-small);
  }
  li.sel {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .code {
    font-size: calc(11.5px * var(--fs-scale));
  }
  .desc {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta,
  .qty,
  .price {
    font-size: calc(11px * var(--fs-scale));
    color: var(--text-muted);
    white-space: nowrap;
  }
  .price {
    min-width: 90px;
  }
  .empty {
    display: block;
    padding: var(--sp-2) var(--sp-3);
    color: var(--text-muted);
  }
  .spin {
    position: absolute;
    right: 8px;
    top: 10px;
    width: 12px;
    height: 12px;
    border: 2px solid var(--border-strong);
    border-top-color: var(--primary);
    border-radius: 50%;
    animation: spin 0.8s linear infinite;
  }
  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }
</style>
