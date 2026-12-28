<script lang="ts">
  import { onMount, tick, untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { Customer, TaxStatus } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { partyTaxNoToSend, partyTaxProblem } from '../../lib/tax/partyTax';
  import PartyTaxFields from '../../lib/tax/PartyTaxFields.svelte';
  import { taxFields } from '../../lib/tax/taxFields.svelte';
  import Modal from '../../lib/components/Modal.svelte';

  interface Props {
    onpick: (customer: Customer | null) => void;
    onclose: () => void;
    initialQuery?: string;
    /** Open straight in quick-create mode (the customer list's Ins action). */
    startCreating?: boolean;
  }
  let { onpick, onclose, initialQuery = '', startCreating = false }: Props = $props();

  let query = $state(untrack(() => initialQuery));
  let hits = $state.raw<Customer[]>([]);
  let index = $state(0);
  let loading = $state(false);
  let creating = $state(false);
  let name = $state('');
  let address = $state('');
  let mobile = $state('');
  let taxStatus = $state<TaxStatus>('UNREGISTERED');
  let taxNo = $state('');
  let createError = $state('');
  let busy = $state(false);
  let listEl: HTMLElement | undefined = $state();
  let timer: ReturnType<typeof setTimeout> | undefined;
  let seq = 0;
  let nameEl: HTMLInputElement | undefined = $state();

  $effect(() => {
    void query;
    clearTimeout(timer);
    timer = setTimeout(() => void search(), 150);
    return () => clearTimeout(timer);
  });

  async function search(): Promise<void> {
    const mine = ++seq;
    loading = true;
    try {
      const found = await api.customers.search({ query: query.trim(), limit: 30 });
      if (mine !== seq) return;
      hits = found;
      index = 0;
    } catch {
      if (mine === seq) hits = [];
    } finally {
      if (mine === seq) loading = false;
    }
  }

  function choose(c: Customer | undefined): void {
    if (!c) return;
    onpick(c);
    onclose();
  }

  function walkIn(): void {
    onpick(null);
    onclose();
  }

  function move(delta: number): void {
    if (hits.length === 0) return;
    index = (index + delta + hits.length) % hits.length;
    void tick().then(() =>
      listEl?.querySelector('[aria-selected="true"]')?.scrollIntoView?.({ block: 'nearest' }),
    );
  }

  function onquerykey(e: KeyboardEvent): void {
    if (e.key === 'ArrowDown') {
      e.preventDefault();
      move(1);
    } else if (e.key === 'ArrowUp') {
      e.preventDefault();
      move(-1);
    } else if (e.key === 'Enter') {
      e.preventDefault();
      choose(hits[index]);
    } else if (e.key === 'Insert') {
      e.preventDefault();
      void startCreate();
    }
  }

  async function startCreate(): Promise<void> {
    creating = true;
    name = query.trim();
    address = '';
    mobile = '';
    taxStatus = 'UNREGISTERED';
    taxNo = '';
    createError = '';
    void taxFields.load();
    await tick();
    nameEl?.focus();
  }

  async function create(): Promise<void> {
    if (busy) return;
    if (name.trim() === '') {
      createError = t('customer.createNameRequired');
      nameEl?.focus();
      return;
    }
    // F17-FR-004: the tax fields are checked and sent only while tax is on (F17-FR-001).
    const taxProblem = taxFields.enabled ? partyTaxProblem(taxStatus, taxNo) : null;
    if (taxProblem) {
      createError = t(taxProblem);
      return;
    }
    busy = true;
    createError = '';
    try {
      const c = await api.customers.create({
        name: name.trim(),
        address1: address.trim(),
        mobile: mobile.trim(),
        ...(taxFields.enabled
          ? { tax_status: taxStatus, tax_no: partyTaxNoToSend(taxStatus, taxNo) }
          : {}),
      });
      onpick(c);
      onclose();
    } catch (e) {
      createError = isApiError(e) ? e.message : t('customer.createFailed');
    } finally {
      busy = false;
    }
  }

  onMount(() => {
    if (startCreating) void startCreate();
  });
</script>

<Modal
  label={t('customerSearch.title')}
  width={720}
  top
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.close' },
    {
      keys: 'insert',
      handler: () => void startCreate(),
      legend: 'legend.quickCreate',
      when: () => !creating,
    },
    {
      keys: 'alt+w',
      handler: walkIn,
      legend: 'legend.walkIn',
      when: () => !creating,
    },
    {
      keys: 'f5',
      handler: () => (creating ? void create() : choose(hits[index])),
      legend: 'legend.save',
    },
  ]}
>
  <div class="head">
    <h2>{t('customerSearch.title')}</h2>
    {#if !creating}
      <div class="row">
        <input
          class="input mono"
          data-autofocus
          aria-label={t('customerSearch.query')}
          placeholder={t('customerSearch.placeholder')}
          autocomplete="off"
          spellcheck="false"
          bind:value={query}
          oninput={() => (index = 0)}
          onkeydown={onquerykey}
        />
        <button class="btn" onclick={walkIn}>{t('customerSearch.walkIn')} <kbd>Alt+W</kbd></button>
        <button class="btn" onclick={() => void startCreate()}>
          {t('customerSearch.quickCreate')} <kbd>Ins</kbd>
        </button>
      </div>
    {:else}
      <div class="create">
        <h3 class="th">{t('customer.createTitle')}</h3>
        <label>
          <span class="th">{t('customer.name')}</span>
          <input bind:this={nameEl} class="input" bind:value={name} />
        </label>
        <label>
          <span class="th">{t('customer.address')}</span>
          <input class="input" bind:value={address} />
        </label>
        <label>
          <span class="th">{t('customer.mobile')}</span>
          <input class="input mono" bind:value={mobile} inputmode="tel" />
        </label>
        {#if taxFields.enabled}
          <PartyTaxFields bind:status={taxStatus} bind:taxNo />
        {/if}
        <p class="error" role="alert">{createError}</p>
        <div class="actions">
          <button class="btn" onclick={() => (creating = false)}>{t('common.cancel')}</button>
          <button class="btn btn-primary" disabled={busy} onclick={() => void create()}>
            {busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
          </button>
        </div>
      </div>
    {/if}
  </div>

  {#if !creating}
    <div
      class="body"
      bind:this={listEl}
      role="listbox"
      aria-label={t('customerSearch.results')}
      aria-busy={loading}
    >
      {#each hits as c, i (c.id)}
        <button
          class="row2"
          class:sel={i === index}
          role="option"
          aria-selected={i === index}
          tabindex="-1"
          onclick={() => choose(c)}
          onmousemove={() => (index = i)}
        >
          <span class="code mono">{c.code}</span>
          <span class="name">{c.name}</span>
          <span class="meta">{c.city}</span>
          <span class="meta mono">{c.mobile || c.phone}</span>
          <span class="meta">{t(`group.${c.group}`)}</span>
          {#if c.on_hold}<span class="pill hold">{t('customer.onHold')}</span>{/if}
          <span class="num mono" class:neg={c.balance > 0}>{formatMoney(c.balance)}</span>
        </button>
      {:else}
        <p class="empty">{loading ? t('common.loading') : t('customerSearch.empty')}</p>
      {/each}
    </div>
    <div class="foot">
      <span class="muted">
        <kbd>↑↓</kbd> <kbd>Enter</kbd> <kbd>Ins</kbd>
        {t('customerSearch.quickCreate')} · <kbd>Esc</kbd>
      </span>
    </div>
  {/if}
</Modal>

<style>
  .head {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
    padding: var(--sp-3) var(--sp-4);
    border-bottom: 1px solid var(--border);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
  }
  .row {
    display: flex;
    gap: var(--sp-2);
    align-items: center;
  }
  .row .input {
    flex: 1;
  }
  .create {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .create h3,
  .create .error,
  .create .actions {
    grid-column: 1 / -1;
  }
  .create label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
  .create label:first-of-type {
    grid-column: 1 / -1;
  }
  .body {
    flex: 1;
    min-height: 220px;
    max-height: 420px;
    overflow-y: auto;
    padding: var(--sp-1) 0;
  }
  .row2 {
    display: grid;
    grid-template-columns: 80px minmax(160px, 1fr) 110px 130px 90px auto 110px;
    gap: var(--sp-2);
    align-items: center;
    width: 100%;
    min-height: 30px;
    padding: 2px var(--sp-4);
    border: 0;
    background: transparent;
    text-align: left;
    cursor: pointer;
    font-size: var(--fs-small);
  }
  .row2.sel {
    background: var(--focus-fill);
    box-shadow: inset 3px 0 0 var(--focus);
  }
  .code {
    font-size: calc(11.5px * var(--fs-scale));
  }
  .name,
  .meta {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }
  .meta {
    font-size: calc(11px * var(--fs-scale));
    color: var(--text-muted);
  }
  .hold {
    background: var(--warning-bg);
    color: var(--warning);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
  .empty {
    padding: var(--sp-6);
    text-align: center;
    color: var(--text-muted);
  }
  .foot {
    padding: var(--sp-2) var(--sp-4);
    border-top: 1px solid var(--border);
    background: var(--surface-2);
    font-size: var(--fs-xs);
  }
</style>
