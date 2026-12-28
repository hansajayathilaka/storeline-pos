<script lang="ts">
  import { untrack } from 'svelte';
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { Supplier, TaxStatus } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import Modal from '../../lib/components/Modal.svelte';
  import { partyTaxNoToSend, partyTaxProblem } from '../../lib/tax/partyTax';
  import PartyTaxFields from '../../lib/tax/PartyTaxFields.svelte';

  interface Props {
    supplier: Supplier;
    onclose: () => void;
    onsaved: (supplier: Supplier) => void;
  }
  let { supplier, onclose, onsaved }: Props = $props();

  // F17-FR-004: the supplier's tax status and tax number, saved through `suppliers_tax_status_set`.
  let status = $state<TaxStatus>(untrack(() => supplier.tax_status));
  let taxNo = $state(untrack(() => supplier.tax_no));
  let error = $state('');
  let busy = $state(false);

  async function save(): Promise<void> {
    if (busy) return;
    const problem = partyTaxProblem(status, taxNo);
    if (problem) {
      error = t(problem);
      return;
    }
    busy = true;
    error = '';
    try {
      const saved = await api.suppliers.setTaxStatus({
        id: supplier.id,
        tax_status: status,
        tax_no: partyTaxNoToSend(status, taxNo),
      });
      onsaved(saved);
    } catch (e) {
      error = isApiError(e) ? e.message : t('tax.party.saveFailed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('tax.party.dialogTitle')}
  width={520}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'f5', handler: () => void save(), legend: 'legend.save' },
  ]}
>
  <div class="dialog">
    <h2>{t('tax.party.dialogTitle')}</h2>
    <p class="muted">{supplier.code} · {supplier.name}</p>
    <div class="grid">
      <PartyTaxFields bind:status bind:taxNo />
    </div>
    <p class="error" role="alert">{error}</p>
    <div class="actions">
      <button class="btn" onclick={onclose}>{t('common.cancel')} <kbd>Esc</kbd></button>
      <button class="btn btn-primary" disabled={busy} onclick={() => void save()}>
        {busy ? t('common.wait') : t('common.save')} <kbd>F5</kbd>
      </button>
    </div>
  </div>
</Modal>

<style>
  .dialog {
    display: flex;
    flex-direction: column;
    gap: var(--sp-3);
    padding: var(--sp-4);
  }
  h2 {
    font-size: calc(18px * var(--fs-scale));
  }
  .grid {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-2) var(--sp-3);
  }
  .error {
    min-height: 1em;
    color: var(--danger);
  }
  .actions {
    display: flex;
    justify-content: flex-end;
    gap: var(--sp-2);
  }
</style>
