<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { RefFields, RefListEntry, RefListKind } from '../../lib/api/types';
  import Self from './RefEntryDialog.svelte';
  import Modal from '../../lib/components/Modal.svelte';
  import { formatPct, parsePct } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { errorText, keyOf } from './refdata.state.svelte';

  interface Props {
    kind: RefListKind;
    /** `null` adds a new entry. */
    entry?: RefListEntry | null;
    /** Categories that can be a parent. */
    parents?: RefListEntry[];
    /** Brands a model can belong to. */
    brands?: RefListEntry[];
    brandId?: number | null;
    /** Offer adding a brand from the model dialog (quick-add on the item form). */
    allowNewBrand?: boolean;
    onsaved: (entry: RefListEntry) => void;
    onclose: () => void;
  }
  let {
    kind,
    entry = null,
    parents = [],
    brands = [],
    brandId = null,
    allowNewBrand = false,
    onsaved,
    onclose,
  }: Props = $props();

  // The dialog is created for one entry; later prop changes do not overwrite what was typed.
  const initial = untrack(() => entry);
  let name = $state(initial?.name ?? '');
  let shortCode = $state(initial?.short_code ?? '');
  let code = $state(initial?.code ?? '');
  let decimals = $state(initial?.allows_decimal ?? false);
  let parent = $state<number | null>(initial?.parent_id ?? null);
  let margin = $state(
    initial?.default_margin_bp == null ? '' : formatPct(initial.default_margin_bp),
  );
  let brand = $state<number | null>(initial?.brand_id ?? untrack(() => brandId));
  let type = $state<'M' | 'T'>(initial?.vehicle_type ?? 'M');
  let error = $state('');
  // One id per dialog, so a retried create is not applied twice.
  const requestId = crypto.randomUUID();
  let busy = $state(false);
  /** A deactivated entry with the same name, offered for reactivation (F03-BR-007). */
  let inactive = $state.raw<RefListEntry | null>(null);

  let addingBrand = $state(false);
  let added = $state.raw<RefListEntry[]>([]);

  const title = $derived(t(`reflist.${initial ? 'edit' : 'add'}.${kind}`));
  const offered = <T extends RefListEntry>(list: T[], current: number | null): T[] =>
    list.filter((e) => e.is_active || e.id === current);

  function fields(): RefFields | null {
    const out: RefFields = { name: name.trim() };
    if (out.name === '') {
      error = t('reflist.nameRequired');
      return null;
    }
    if (kind === 'UNIT' || kind === 'BANK') {
      if (code.trim() === '') {
        error = t('reflist.codeRequired');
        return null;
      }
      out.code = code.trim();
    }
    if (kind === 'UNIT') out.allows_decimal = decimals;
    if (kind === 'CATEGORY') {
      if (parent !== null) out.parent_id = parent;
      if (margin.trim() !== '') {
        const parsed = parsePct(margin);
        if (!parsed.ok) {
          error = t(`input.error.${parsed.reason}`);
          return null;
        }
        out.default_margin_bp = parsed.value;
      }
    }
    if (kind === 'VEHICLE_MODEL') {
      if (brand === null) {
        error = t('reflist.brandRequired');
        return null;
      }
      out.brand_id = brand;
      out.vehicle_type = type;
    }
    if ((kind === 'CATEGORY' || kind === 'VEHICLE_MODEL') && shortCode.trim() !== '')
      out.short_code = shortCode.trim();
    return out;
  }

  async function run(write: () => Promise<RefListEntry>): Promise<void> {
    if (busy) return;
    busy = true;
    error = '';
    inactive = null;
    try {
      onsaved(await write());
    } catch (e) {
      error = errorText(e);
      const details = isApiError(e) ? e.details : undefined;
      const existing = details?.existing as RefListEntry | undefined;
      if (details?.reason === 'DUPLICATE' && existing && !existing.is_active) inactive = existing;
    } finally {
      busy = false;
    }
  }

  function save(): void {
    const values = fields();
    if (!values) return;
    void run(() =>
      initial
        ? api.refdata.update({
            ...keyOf(initial),
            fields: values,
            // Units have no row version.
            ...(kind === 'UNIT' ? {} : { row_version: initial.row_version }),
          })
        : api.refdata.create({ client_request_id: requestId, kind, fields: values }),
    );
  }

  function reactivate(): void {
    const found = inactive;
    if (found) void run(() => api.refdata.reactivate(keyOf(found)));
  }
</script>

<Modal
  label={title}
  width={460}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'f5', handler: save, legend: 'legend.save' },
  ]}
>
  <form
    class="dialog-body"
    onsubmit={(e) => {
      e.preventDefault();
      save();
    }}
  >
    <h2>{title}</h2>
    {#if kind === 'VEHICLE_MODEL'}
      <label>
        <span class="th">{t('reflist.brand')}</span>
        <select class="input" bind:value={brand}>
          <option value={null}>—</option>
          {#each offered([...brands, ...added], brand) as b (b.id)}<option value={b.id}>
              {b.name}
            </option>{/each}
        </select>
      </label>
      {#if allowNewBrand}
        <button type="button" class="btn" onclick={() => (addingBrand = true)}>
          {t('reflist.add.VEHICLE_BRAND')}
        </button>
      {/if}
    {/if}
    {#if kind === 'UNIT' || kind === 'BANK'}
      <label>
        <span class="th">{t('reflist.code')}</span>
        <input
          class="input mono"
          data-autofocus={initial === null ? true : undefined}
          bind:value={code}
          readonly={kind === 'UNIT' && initial !== null}
        />
      </label>
    {/if}
    <label>
      <span class="th">{t('reflist.name')}</span>
      <input class="input" data-autofocus bind:value={name} />
    </label>
    {#if kind === 'CATEGORY' || kind === 'VEHICLE_MODEL'}
      <label>
        <span class="th">{t('reflist.shortCode')}</span>
        <input class="input mono" bind:value={shortCode} />
      </label>
    {/if}
    {#if kind === 'UNIT'}
      <label class="chk">
        <input type="checkbox" bind:checked={decimals} />
        {t('reflist.allowsDecimal')}
      </label>
    {/if}
    {#if kind === 'CATEGORY'}
      <label>
        <span class="th">{t('reflist.parent')}</span>
        <select class="input" bind:value={parent}>
          <option value={null}>—</option>
          {#each offered(parents, parent) as p (p.id)}
            {#if p.id !== initial?.id && p.parent_id === null}
              <option value={p.id}>{p.name}</option>
            {/if}
          {/each}
        </select>
      </label>
      <label>
        <span class="th">{t('reflist.margin')}</span>
        <input class="input num" inputmode="decimal" bind:value={margin} />
      </label>
    {/if}
    {#if kind === 'VEHICLE_MODEL'}
      <label>
        <span class="th">{t('reflist.type')}</span>
        <select class="input" bind:value={type}>
          <option value="M">{t('reflist.type.M')}</option>
          <option value="T">{t('reflist.type.T')}</option>
        </select>
      </label>
    {/if}
    <p class="error" role="alert">{error}</p>
    <div class="buttons">
      {#if inactive}
        <button type="button" class="btn" onclick={reactivate}>
          {t('reflist.reactivate', { name: inactive.name })}
        </button>
      {/if}
      <button type="button" class="btn" onclick={onclose}>
        {t('common.cancel')} <kbd>Esc</kbd>
      </button>
      <button type="submit" class="btn btn-primary" disabled={busy}>
        {busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    </div>
  </form>
</Modal>

{#if addingBrand}
  <Self
    kind="VEHICLE_BRAND"
    onsaved={(saved) => {
      added = [...added, saved];
      brand = saved.id;
      addingBrand = false;
    }}
    onclose={() => (addingBrand = false)}
  />
{/if}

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
  label.chk {
    flex-direction: row;
    align-items: center;
    gap: var(--sp-2);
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
