<script lang="ts">
  // F17-FR-004: a party's tax status and tax number, as two fields for the caller's grid. The
  // screens render it only while tax is on (F17-FR-001).
  import type { TaxStatus } from '../api/types';
  import { t } from '../i18n';
  import { TAX_STATUSES } from './partyTax';

  let { status = $bindable(), taxNo = $bindable() }: { status: TaxStatus; taxNo: string } =
    $props();
</script>

<label>
  <span class="th">{t('tax.party.status')}</span>
  <select class="input" bind:value={status} aria-label={t('tax.party.status')}>
    {#each TAX_STATUSES as s (s)}<option value={s}>{t(`tax.status.${s}`)}</option>{/each}
  </select>
</label>
<label>
  <span class="th">{t('tax.party.taxNo')}</span>
  <input class="input mono" bind:value={taxNo} disabled={status !== 'REGISTERED'} />
</label>

<style>
  label {
    display: flex;
    flex-direction: column;
    gap: 2px;
  }
</style>
