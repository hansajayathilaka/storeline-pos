<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { RefFields, RefListEntry, RefListKind } from '../../lib/api/types';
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
    onsaved: (entry: RefListEntry) => void;
    onclose: () => void;
  }
  let {
    kind,
    entry = null,
    parents = [],
    brands = [],
    brandId = null,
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
  /** Typed brand name; `null` until the user edits it, so a late brand list still fills it in. */
  let typedBrand = $state<string | null>(null);
  let type = $state<'M' | 'T'>(initial?.vehicle_type ?? 'M');
  let error = $state('');
  // One id per dialog, so a retried create is not applied twice.
  const requestId = crypto.randomUUID();
  const brandListId = `brands-${requestId}`;
  let busy = $state(false);
  /** A deactivated entry with the same name, offered for reactivation (F03-BR-007). */
  let inactive = $state.raw<RefListEntry | null>(null);

  /** Brands created from this dialog, kept so a retry after a failed model save reuses them. */
  let added = $state.raw<RefListEntry[]>([]);
  const brandRequestIds: Record<string, string> = {};

  const title = $derived(t(`reflist.${initial ? 'edit' : 'add'}.${kind}`));
  const offered = <T extends RefListEntry>(list: T[], current: number | null): T[] =>
    list.filter((e) => e.is_active || e.id === current);

  const ownBrandId = initial?.brand_id ?? untrack(() => brandId);
  // A brand created or reactivated here replaces the stale copy in the list passed in.
  const allBrands = $derived([
    ...brands.filter((b) => !added.some((a) => a.id === b.id)),
    ...added,
  ]);
  const brandName = $derived(
    typedBrand ?? allBrands.find((b) => b.id === ownBrandId)?.name ?? initial?.brand_name ?? '',
  );
  const brandMatch = $derived(
    allBrands.find((b) => b.name.toLowerCase() === brandName.trim().toLowerCase()),
  );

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
      if (brandName.trim() === '') {
        error = t('reflist.brandRequired');
        return null;
      }
      if (brandMatch && !brandMatch.is_active && brandMatch.id !== ownBrandId) {
        error = t('reflist.brandInactive', { name: brandMatch.name });
        inactive = brandMatch;
        return null;
      }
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

  /** The id of the typed brand, creating the brand first when it is not in the list. */
  async function brandIdFor(typed: string): Promise<number> {
    if (brandMatch) return brandMatch.id;
    const created = await api.refdata.create({
      client_request_id: (brandRequestIds[typed.toLowerCase()] ??= crypto.randomUUID()),
      kind: 'VEHICLE_BRAND',
      fields: { name: typed },
    });
    added = [...added, created];
    return created.id;
  }

  function save(): void {
    inactive = null;
    const values = fields();
    if (!values) return;
    void run(async () => {
      if (kind === 'VEHICLE_MODEL') values.brand_id = await brandIdFor(brandName.trim());
      return initial
        ? api.refdata.update({
            ...keyOf(initial),
            fields: values,
            // Units have no row version.
            ...(kind === 'UNIT' ? {} : { row_version: initial.row_version }),
          })
        : api.refdata.create({ client_request_id: requestId, kind, fields: values });
    });
  }

  async function reactivate(): Promise<void> {
    const found = inactive;
    if (!found) return;
    if (found.kind === kind) return run(() => api.refdata.reactivate(keyOf(found)));
    // An inactive brand: reactivate it and stay, so the model can still be saved.
    try {
      const active = await api.refdata.reactivate(keyOf(found));
      added = [...added, active];
      inactive = null;
      error = '';
    } catch (e) {
      error = errorText(e);
    }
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
        <input
          class="input"
          list={brandListId}
          autocomplete="off"
          data-autofocus={initial === null && brandId === null ? true : undefined}
          value={brandName}
          oninput={(e) => {
            typedBrand = e.currentTarget.value;
            inactive = null;
          }}
        />
        <datalist id={brandListId}>
          {#each offered(allBrands, ownBrandId) as b (b.id)}<option value={b.name}></option>{/each}
        </datalist>
      </label>
      {#if brandName.trim() !== '' && !brandMatch}
        <p class="muted hint">{t('reflist.brandNew', { name: brandName.trim() })}</p>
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
      <input
        class="input"
        data-autofocus={kind !== 'VEHICLE_MODEL' || initial !== null || brandId !== null
          ? true
          : undefined}
        bind:value={name}
      />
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

<style>
  .dialog-body {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-5);
  }
  h2 {
    font-size: calc(17px * var(--fs-scale));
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
  .hint {
    font-size: var(--fs-small);
  }
  .error {
    min-height: 16px;
    color: var(--danger);
    font-size: var(--fs-small);
  }
</style>
