<script lang="ts">
  import { onMount } from 'svelte';
  import { isApiError } from '../../lib/api/transport';
  import type { ApiError, SetupOwnerRequest } from '../../lib/api/types';
  import { t } from '../../lib/i18n';
  import { BUSINESS_TYPES, type BusinessType } from './businessType';

  interface Props {
    /** Throws the backend ApiError on failure (VALIDATION carries `details.errors`). */
    onsubmit: (req: SetupOwnerRequest, businessType: BusinessType) => Promise<void>;
  }
  let { onsubmit }: Props = $props();

  type Field = 'code' | 'full_name' | 'password' | 'pin';

  let code = $state('');
  let fullName = $state('');
  let businessType = $state<BusinessType>('VEHICLE_PARTS');
  let password = $state('');
  let confirmPassword = $state('');
  let pin = $state('');
  let confirmPin = $state('');
  let busy = $state(false);
  let error = $state('');
  let fieldErrors = $state<Partial<Record<Field, string>>>({});

  let codeEl: HTMLInputElement | undefined = $state();
  let nameEl: HTMLInputElement | undefined = $state();
  let businessEl: HTMLSelectElement | undefined = $state();
  let passwordEl: HTMLInputElement | undefined = $state();
  let confirmPasswordEl: HTMLInputElement | undefined = $state();
  let pinEl: HTMLInputElement | undefined = $state();
  let confirmPinEl: HTMLInputElement | undefined = $state();
  const inOrder = () => [
    codeEl,
    nameEl,
    businessEl,
    passwordEl,
    confirmPasswordEl,
    pinEl,
    confirmPinEl,
  ];

  onMount(() => codeEl?.focus());

  /** Enter moves to the next field; Enter on the last field creates the account. */
  function enter(e: KeyboardEvent, index: number): void {
    if (e.key !== 'Enter') return;
    e.preventDefault();
    const next = inOrder()[index + 1];
    if (next) next.focus();
    else void submit();
  }

  /** The same rules the backend applies (F01-FR-001, F01-BR-002); the backend has the last word. */
  function validate(): Partial<Record<Field, string>> {
    const errors: Partial<Record<Field, string>> = {};
    if (!/^[A-Z0-9-]{2,20}$/.test(code.trim().toUpperCase())) errors.code = t('setup.err.code');
    if (fullName.trim() === '') errors.full_name = t('setup.err.name');
    if (password.length < 6) errors.password = t('setup.err.passwordShort');
    else if (password !== confirmPassword) errors.password = t('setup.err.passwordMismatch');
    if (!/^\d{4,6}$/.test(pin)) {
      errors.pin = /^\d*$/.test(pin) ? t('setup.err.pinLength') : t('setup.err.pinNotNumeric');
    } else if (pin === code.trim().toUpperCase()) {
      errors.pin = t('setup.err.pinCode');
    } else if (pin !== confirmPin) {
      errors.pin = t('setup.err.pinMismatch');
    }
    return errors;
  }

  /** Backend VALIDATION codes (sl-app `secret_error`, `parse_user_code`, `require_text`) → the client's wording. */
  const BACKEND_MESSAGE: Record<string, string> = {
    INVALID_CODE: 'setup.err.code',
    REQUIRED: 'setup.err.name',
    PASSWORD_TOO_SHORT: 'setup.err.passwordShort',
    PIN_LENGTH: 'setup.err.pinLength',
    PIN_NOT_NUMERIC: 'setup.err.pinNotNumeric',
    PIN_EQUALS_CODE: 'setup.err.pinCode',
  };

  const FIELD_EL: Record<Field, () => HTMLInputElement | undefined> = {
    code: () => codeEl,
    full_name: () => nameEl,
    password: () => passwordEl,
    pin: () => pinEl,
  };

  /** Backend VALIDATION details → the matching field's message (translated by code, else the backend text). */
  function fromBackend(e: ApiError): Partial<Record<Field, string>> {
    const list = (e.details as { errors?: unknown } | undefined)?.errors;
    const out: Partial<Record<Field, string>> = {};
    if (!Array.isArray(list)) return out;
    for (const fe of list as { field: string; code: string; message: string }[]) {
      const field = fe.field as Field;
      if (!(field in FIELD_EL)) continue;
      // Same wording as the client rules; an unknown code shows the backend's own (English, safe) text.
      out[field] = BACKEND_MESSAGE[fe.code] ? t(BACKEND_MESSAGE[fe.code] as string) : fe.message;
    }
    return out;
  }

  async function submit(): Promise<void> {
    if (busy) return;
    error = '';
    const local = validate();
    fieldErrors = local;
    const first = (Object.keys(local)[0] ?? null) as Field | null;
    if (first) {
      error = t('setup.err.check');
      FIELD_EL[first]()?.focus();
      return;
    }
    busy = true;
    try {
      await onsubmit(
        {
          code: code.trim().toUpperCase(),
          full_name: fullName.trim(),
          password,
          pin,
        },
        businessType,
      );
    } catch (e) {
      if (isApiError(e)) {
        const backend = fromBackend(e);
        fieldErrors = backend;
        error = Object.keys(backend).length > 0 ? t('setup.err.check') : e.message;
        const bad = (Object.keys(backend)[0] ?? null) as Field | null;
        if (bad) FIELD_EL[bad]()?.focus();
      } else {
        error = t('setup.err.unknown');
      }
      password = '';
      confirmPassword = '';
      pin = '';
      confirmPin = '';
    } finally {
      busy = false;
    }
  }
</script>

<form
  class="form"
  aria-label={t('setup.title')}
  onsubmit={(e) => {
    e.preventDefault();
    void submit();
  }}
>
  <label class="full">
    <span class="th">{t('setup.code')}</span>
    <input
      bind:this={codeEl}
      class="input mono"
      bind:value={code}
      autocomplete="off"
      autocapitalize="characters"
      spellcheck="false"
      aria-invalid={fieldErrors.code ? 'true' : undefined}
      aria-describedby={fieldErrors.code ? 'setup-err-code' : undefined}
      onkeydown={(e) => enter(e, 0)}
    />
    {#if fieldErrors.code}<span id="setup-err-code" class="fe">{fieldErrors.code}</span>{/if}
  </label>
  <label class="full">
    <span class="th">{t('setup.name')}</span>
    <input
      bind:this={nameEl}
      class="input"
      bind:value={fullName}
      autocomplete="name"
      aria-invalid={fieldErrors.full_name ? 'true' : undefined}
      aria-describedby={fieldErrors.full_name ? 'setup-err-name' : undefined}
      onkeydown={(e) => enter(e, 1)}
    />
    {#if fieldErrors.full_name}<span id="setup-err-name" class="fe">
        {fieldErrors.full_name}
      </span>{/if}
  </label>
  <label class="full">
    <span class="th">{t('setup.businessType')}</span>
    <select
      bind:this={businessEl}
      class="input"
      bind:value={businessType}
      aria-describedby="setup-hint-business"
      onkeydown={(e) => enter(e, 2)}
    >
      {#each BUSINESS_TYPES as type (type)}
        <option value={type}>{t(`setup.businessType.${type}`)}</option>
      {/each}
    </select>
  </label>
  <span id="setup-hint-business" class="hint">{t(`setup.businessHint.${businessType}`)}</span>
  <div class="pair">
    <div class="cell">
      <label>
        <span class="th">{t('setup.password')}</span>
        <input
          bind:this={passwordEl}
          class="input mono"
          type="password"
          bind:value={password}
          autocomplete="new-password"
          aria-invalid={fieldErrors.password ? 'true' : undefined}
          aria-describedby="setup-hint-password"
          onkeydown={(e) => enter(e, 3)}
        />
      </label>
      <span id="setup-hint-password" class="hint">{t('setup.passwordHint')}</span>
    </div>
    <div class="cell">
      <label>
        <span class="th">{t('setup.confirmPassword')}</span>
        <input
          bind:this={confirmPasswordEl}
          class="input mono"
          type="password"
          bind:value={confirmPassword}
          autocomplete="new-password"
          onkeydown={(e) => enter(e, 4)}
        />
      </label>
    </div>
  </div>
  {#if fieldErrors.password}<span class="fe">{fieldErrors.password}</span>{/if}
  <div class="pair">
    <div class="cell">
      <label>
        <span class="th">{t('setup.pin')}</span>
        <input
          bind:this={pinEl}
          class="input mono"
          type="password"
          inputmode="numeric"
          maxlength="6"
          bind:value={pin}
          autocomplete="off"
          aria-invalid={fieldErrors.pin ? 'true' : undefined}
          aria-describedby="setup-hint-pin"
          onkeydown={(e) => enter(e, 5)}
        />
      </label>
      <span id="setup-hint-pin" class="hint">{t('setup.pinHint')}</span>
    </div>
    <div class="cell">
      <label>
        <span class="th">{t('setup.confirmPin')}</span>
        <input
          bind:this={confirmPinEl}
          class="input mono"
          type="password"
          inputmode="numeric"
          maxlength="6"
          bind:value={confirmPin}
          autocomplete="off"
          onkeydown={(e) => enter(e, 6)}
        />
      </label>
    </div>
  </div>
  {#if fieldErrors.pin}<span class="fe">{fieldErrors.pin}</span>{/if}
  <p class="error" role="alert" aria-live="assertive">{error}</p>
  <button class="btn btn-primary" type="submit" disabled={busy}>
    {busy ? t('common.wait') : t('setup.submit')} <kbd>Enter</kbd>
  </button>
</form>

<style>
  .form {
    display: flex;
    flex-direction: column;
    gap: var(--sp-2);
  }
  label {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    gap: var(--sp-3);
  }
  .cell {
    display: flex;
    flex-direction: column;
    gap: var(--sp-1);
    min-width: 0;
  }
  .fe {
    color: var(--danger);
    font-size: var(--fs-xs);
    font-weight: 600;
  }
  .hint {
    color: var(--text-muted, inherit);
    font-size: var(--fs-xs);
  }
  .error {
    min-height: 20px;
    color: var(--danger);
    font-size: var(--fs-small);
    font-weight: 600;
  }
</style>
