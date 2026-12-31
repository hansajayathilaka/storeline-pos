<script lang="ts">
  // F15-FR-021/022: the commission schemes. A flat scheme (a percentage of sales or of gross profit) is
  // made and changed here; the rules and bands of other scheme types are kept as they are.
  import { onMount } from 'svelte';
  import { api } from '../../lib/api/client';
  import type { CommissionScheme } from '../../lib/api/generated/CommissionScheme';
  import { isApiError } from '../../lib/api/transport';
  import ErrorPanel from '../../lib/components/ErrorPanel.svelte';
  import FormDialog from '../../lib/components/FormDialog.svelte';
  import { flag, num, text, type FormField, type FormSubmit } from '../../lib/components/form';
  import Modal from '../../lib/components/Modal.svelte';
  import { formatPct } from '../../lib/format';
  import { t } from '../../lib/i18n';

  interface Props {
    canEdit: boolean;
    onclose: () => void;
  }
  let { canEdit, onclose }: Props = $props();

  let schemes = $state.raw<CommissionScheme[]>([]);
  let error = $state('');
  let form = $state.raw<{ scheme?: CommissionScheme } | null>(null);

  onMount(() => void load());

  async function load(): Promise<void> {
    try {
      schemes = (await api.direct('commission_schemes_list', { include_inactive: true })).schemes;
      error = '';
    } catch (e) {
      error = isApiError(e) ? e.message : t('common.loadFailed');
    }
  }

  function fields(scheme: CommissionScheme | undefined): FormField[] {
    const flat = !scheme || scheme.scheme_type === 'FLAT';
    return [
      { name: 'name', label: t('mech.scheme.name'), type: 'text', required: true, wide: true },
      ...(flat
        ? ([
            { name: 'default_rate_bp', label: t('mech.scheme.rate'), type: 'pct' },
            {
              name: 'base',
              label: t('mech.scheme.base'),
              type: 'select',
              options: [
                { value: 'SALES', label: t('mech.scheme.SALES') },
                { value: 'GROSS_PROFIT', label: t('mech.scheme.GROSS_PROFIT') },
              ],
            },
          ] satisfies FormField[])
        : []),
      {
        name: 'payable_on',
        label: t('mech.scheme.payable'),
        type: 'select',
        wide: true,
        options: [
          { value: 'POSTING', label: t('mech.scheme.POSTING') },
          { value: 'FULL_PAYMENT', label: t('mech.scheme.FULL_PAYMENT') },
        ],
      },
      {
        name: 'include_non_stock',
        label: t('mech.scheme.nonStock'),
        type: 'check',
        wide: true,
      },
      ...(scheme
        ? [{ name: 'is_active', label: t('sup.form.active'), type: 'check' } satisfies FormField]
        : []),
    ];
  }

  async function submit(
    scheme: CommissionScheme | undefined,
    { values, requestId }: FormSubmit,
  ): Promise<void> {
    const common = {
      name: text(values, 'name'),
      include_non_stock: flag(values, 'include_non_stock'),
      payable_on: text(values, 'payable_on'),
    };
    if (!scheme) {
      await api.direct('commission_schemes_create', {
        client_request_id: requestId,
        ...common,
        scheme_type: 'FLAT',
        base: text(values, 'base'),
        default_rate_bp: num(values, 'default_rate_bp'),
        rules: [],
        tiers: [],
      });
    } else {
      const flat = scheme.scheme_type === 'FLAT';
      await api.direct('commission_schemes_update', {
        id: scheme.id,
        ...common,
        scheme_type: scheme.scheme_type,
        base: flat ? text(values, 'base') : scheme.base,
        default_rate_bp: flat ? num(values, 'default_rate_bp') : scheme.default_rate_bp,
        is_active: flag(values, 'is_active'),
        rules: scheme.rules.map((r) => ({
          ...(r.category_id !== null ? { category_id: r.category_id } : {}),
          ...(r.make_id !== null ? { make_id: r.make_id } : {}),
          ...(r.item_id !== null ? { item_id: r.item_id } : {}),
          rate_bp: r.rate_bp,
          fixed_amount: r.fixed_amount,
        })),
        tiers: scheme.tiers.map((x) => ({
          from_amount: x.from_amount,
          ...(x.to_amount !== null ? { to_amount: x.to_amount } : {}),
          rate_bp: x.rate_bp,
          fixed_amount: x.fixed_amount,
        })),
        row_version: scheme.row_version,
      });
    }
    form = null;
    await load();
  }
</script>

{#if form}
  {@const scheme = form.scheme}
  <FormDialog
    title={scheme ? t('mech.scheme.edit') : t('mech.scheme.new')}
    width={560}
    fields={fields(scheme)}
    initial={scheme
      ? {
          name: scheme.name,
          default_rate_bp: scheme.default_rate_bp,
          base: scheme.base,
          payable_on: scheme.payable_on,
          include_non_stock: scheme.include_non_stock,
          is_active: scheme.is_active,
        }
      : { base: 'SALES', payable_on: 'FULL_PAYMENT' }}
    onsubmit={(s) => submit(scheme, s)}
    onclose={() => (form = null)}
  />
{:else}
  <Modal
    label={t('mech.schemes')}
    width={680}
    onbackdrop={onclose}
    bindings={[
      { keys: 'escape', handler: onclose, legend: 'legend.close' },
      { keys: 'insert', handler: () => void (form = canEdit ? {} : null), legend: 'legend.new' },
    ]}
  >
    <div class="box">
      <h2>{t('mech.schemes')}</h2>
      <ErrorPanel message={error} />
      <div class="tablewrap">
        <table>
          <thead>
            <tr>
              <th>{t('mech.scheme.name')}</th>
              <th>{t('mech.scheme.type')}</th>
              <th class="num">{t('mech.rate')}</th>
              <th class="num">{t('mech.title')}</th>
              <th>{t('mech.status')}</th>
              <th></th>
            </tr>
          </thead>
          <tbody>
            {#each schemes as s (s.id)}
              <tr>
                <td>{s.name}</td>
                <td>{t(`mech.scheme.type.${s.scheme_type}`)}</td>
                <td class="num">
                  {s.scheme_type === 'FLAT' ? formatPct(s.default_rate_bp) : '—'}
                </td>
                <td class="num">{s.mechanic_count}</td>
                <td>{s.is_active ? t('usr.active') : t('usr.inactive')}</td>
                <td>
                  {#if canEdit}
                    <button class="btn" onclick={() => (form = { scheme: s })}>
                      {t('legend.edit')}
                    </button>
                  {/if}
                </td>
              </tr>
            {:else}
              <tr><td colspan="6" class="empty">{t('mech.scheme.empty')}</td></tr>
            {/each}
          </tbody>
        </table>
      </div>
      <div class="actions">
        {#if canEdit}
          <button class="btn btn-primary" data-autofocus onclick={() => (form = {})}>
            {t('mech.scheme.new')} <kbd>Ins</kbd>
          </button>
        {/if}
        <button class="btn" onclick={onclose}>{t('common.close')} <kbd>Esc</kbd></button>
      </div>
    </div>
  </Modal>
{/if}

<style>
  .box {
    display: flex;
    flex-direction: column;
    gap: 12px;
    min-height: 0;
    padding: 16px;
  }
  h2 {
    margin: 0;
  }
  .tablewrap {
    overflow: auto;
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: 8px;
  }
</style>
