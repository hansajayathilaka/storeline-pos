<script lang="ts">
  import { api } from '../../lib/api/client';
  import { isApiError } from '../../lib/api/transport';
  import type { ArWriteOffResult } from '../../lib/api/types';
  import { formatMoney } from '../../lib/format';
  import { inputsReady } from '../../lib/components/inputGuard';
  import { t } from '../../lib/i18n';
  import Modal from '../../lib/components/Modal.svelte';
  import MoneyInput from '../../lib/components/MoneyInput.svelte';

  interface Props {
    onclose: () => void;
    onposted: (result: ArWriteOffResult) => void;
  }
  let { onclose, onposted }: Props = $props();

  function newRequestId(): string {
    const c = globalThis.crypto as Crypto | undefined;
    if (c && typeof c.randomUUID === 'function') return c.randomUUID();
    return `wo-${Date.now().toString(36)}-${Math.floor(Math.random() * 1e9).toString(36)}`;
  }

  // One request id per dialog opening: a repeated Post after a lost reply cannot write off twice.
  const requestId = newRequestId();
  let threshold = $state(0);
  let reason = $state('');
  let preview = $state.raw<ArWriteOffResult | null>(null);
  let error = $state('');
  let busy = $state(false);

  // A preview is needed before posting, and changing the inputs drops it.
  function changed(): void {
    preview = null;
    error = '';
  }

  function validate(): string {
    if (threshold <= 0) return t('writeOff.thresholdRequired');
    const r = reason.trim();
    if (r.length < 3 || r.length > 200) return t('writeOff.reasonRequired');
    return '';
  }

  async function run(dryRun: boolean): Promise<void> {
    if (busy || !inputsReady()) return;
    error = validate();
    if (error !== '') return;
    busy = true;
    try {
      const res = await api.ar.writeOff({
        client_request_id: requestId,
        threshold,
        reason: reason.trim(),
        customer_ids: [],
        dry_run: dryRun,
      });
      if (dryRun) {
        preview = res;
        if (res.rows.length === 0) error = t('writeOff.none');
      } else {
        onposted(res);
      }
    } catch (e) {
      error = isApiError(e) ? e.message : t('writeOff.failed');
    } finally {
      busy = false;
    }
  }
</script>

<Modal
  label={t('writeOff.title')}
  width={680}
  onbackdrop={onclose}
  bindings={[
    { keys: 'escape', handler: onclose, legend: 'legend.cancel' },
    { keys: 'alt+p', handler: () => void run(true), legend: 'writeOff.preview' },
    {
      keys: 'alt+s',
      handler: () => {
        if (preview && preview.rows.length > 0) void run(false);
      },
      legend: 'legend.post',
    },
  ]}
>
  <div class="dialog">
    <h2>{t('writeOff.title')}</h2>
    <p class="muted">{t('writeOff.help')}</p>
    <div class="row">
      <label>
        <span class="th">{t('writeOff.threshold')}</span>
        <MoneyInput
          label={t('writeOff.threshold')}
          value={threshold}
          autofocus
          onchange={(v) => {
            threshold = v;
            changed();
          }}
        />
      </label>
      <label class="grow">
        <span class="th">{t('writeOff.reason')}</span>
        <input class="input" bind:value={reason} maxlength="200" oninput={changed} />
      </label>
    </div>

    {#if preview && preview.rows.length > 0}
      <table class="preview">
        <thead>
          <tr>
            <th>{t('writeOff.code')}</th>
            <th>{t('writeOff.customer')}</th>
            <th class="num">{t('writeOff.balance')}</th>
            <th class="num">{t('writeOff.amount')}</th>
          </tr>
        </thead>
        <tbody>
          {#each preview.rows as r (r.customer_id)}
            <tr>
              <td class="mono">{r.customer_code}</td>
              <td>{r.customer_name}</td>
              <td class="num">{formatMoney(r.balance)}</td>
              <td class="num">{formatMoney(r.amount)}</td>
            </tr>
          {/each}
        </tbody>
        <tfoot>
          <tr>
            <th colspan="3">{t('writeOff.total')}</th>
            <th class="num">{formatMoney(preview.total)}</th>
          </tr>
        </tfoot>
      </table>
    {/if}

    {#if error}<p class="error" role="alert">{error}</p>{/if}

    <div class="actions">
      <button class="btn" type="button" onclick={onclose}>
        {t('legend.cancel')} <kbd>Esc</kbd>
      </button>
      <button class="btn" type="button" disabled={busy} onclick={() => void run(true)}>
        {t('writeOff.preview')} <kbd>Alt+P</kbd>
      </button>
      <button
        class="btn btn-primary"
        type="button"
        disabled={busy || !preview || preview.rows.length === 0}
        onclick={() => void run(false)}
      >
        {t('writeOff.post')} <kbd>Alt+S</kbd>
      </button>
    </div>
  </div>
</Modal>
