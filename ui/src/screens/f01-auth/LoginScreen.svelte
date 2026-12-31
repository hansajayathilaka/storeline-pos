<script lang="ts">
  import CredentialsForm from '../../lib/components/CredentialsForm.svelte';
  import { prototypeTools } from '../../lib/api/client';
  import { t } from '../../lib/i18n';
  import { session } from '../../lib/session/session.svelte';
  import { applyBusinessType, businessTypeNotSaved } from './businessType';
  import OwnerSetupForm from './OwnerSetupForm.svelte';
  import RecoverOwnerDialog from './RecoverOwnerDialog.svelte';
  import RecoveryCodePanel from './RecoveryCodePanel.svelte';

  let recovering = $state(false);
  let newCode = $state('');
  let typeSaved: Promise<boolean> = Promise.resolve(true);

  /** A business type that was not saved is said on the dashboard, where the notice can be read. */
  function finishSetup(): void {
    session.completeSetup();
    void typeSaved.then((ok) => {
      if (!ok) businessTypeNotSaved();
    });
  }
</script>

<main class="login">
  <aside class="brand">
    <div class="mark" aria-hidden="true"></div>
    <h1>{t('app.name')}</h1>
    <p class="tag">{t('login.tagline')}</p>
    <ul>
      <li>{t('login.point1')}</li>
      <li>{t('login.point2')}</li>
      <li>{t('login.point3')}</li>
    </ul>
    {#if prototypeTools}
      <p class="proto">{t('status.prototype')} · {t('login.protoNote')}</p>
    {/if}
  </aside>
  <section class="panel">
    {#if session.pendingSetup}
      <!-- F01-FR-001: the one-time recovery code, before the Owner's dashboard opens. -->
      <RecoveryCodePanel code={session.pendingSetup.recoveryCode} onContinue={finishSetup} />
    {:else if newCode}
      <RecoveryCodePanel code={newCode} onContinue={() => (newCode = '')} />
    {:else if session.setupRequired === true}
      <h2>{t('setup.title')}</h2>
      <p class="muted sub">{t('setup.subtitle')}</p>
      <OwnerSetupForm
        onsubmit={async (req, type) => {
          await session.setupOwner(req);
          // Saved at once: closing the app at the recovery code must not lose it.
          typeSaved = applyBusinessType(type);
        }}
      />
    {:else}
      <h2>{t('login.title')}</h2>
      <p class="muted sub">{t('login.subtitle')}</p>
      <CredentialsForm
        scope="screen"
        initialCode={session.lastUserCode}
        submitLabel={t('login.submit')}
        onsubmit={(code, secret) => session.login(code, secret)}
      />
      <button class="btn forgot" type="button" onclick={() => (recovering = true)}>
        {t('recover.open')}
      </button>
    {/if}
  </section>
</main>

{#if recovering}
  <RecoverOwnerDialog
    userCode={session.lastUserCode}
    onclose={() => (recovering = false)}
    onrecovered={(code) => {
      recovering = false;
      newCode = code;
    }}
  />
{/if}

<style>
  .forgot {
    align-self: flex-start;
    margin-top: 12px;
  }
  .login {
    display: grid;
    grid-template-columns: minmax(300px, 5fr) minmax(420px, 6fr);
    height: 100%;
    background: var(--bg);
  }
  .brand {
    display: flex;
    flex-direction: column;
    justify-content: center;
    gap: var(--sp-3);
    padding: var(--sp-8) 56px;
    background: var(--sidebar);
    color: var(--sidebar-text);
  }
  .mark {
    width: 44px;
    height: 44px;
    border-radius: 9px;
    background: linear-gradient(135deg, #0b6e5f 0 50%, #2bb39a 50% 100%);
    box-shadow: inset 0 0 0 3px rgb(255 255 255 / 14%);
  }
  h1 {
    font-size: calc(34px * var(--fs-scale));
    letter-spacing: 0.02em;
  }
  .tag {
    color: var(--sidebar-muted);
    font-size: calc(16px * var(--fs-scale));
  }
  ul {
    margin: var(--sp-4) 0 0;
    padding: 0;
    list-style: none;
    display: grid;
    gap: var(--sp-2);
    color: var(--sidebar-text);
  }
  li::before {
    content: '▸';
    color: #2bb39a;
    margin-right: var(--sp-2);
  }
  .proto {
    margin-top: var(--sp-6);
    padding: var(--sp-2) var(--sp-3);
    border: 1px solid #f5b94a;
    border-radius: var(--radius);
    color: #f5b94a;
    font-size: var(--fs-small);
    font-weight: 600;
    letter-spacing: 0.03em;
  }
  .panel {
    align-self: center;
    justify-self: center;
    width: min(460px, calc(100% - 48px));
    max-height: 100%;
    overflow-y: auto;
    padding: var(--sp-6);
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: 6px;
  }
  h2 {
    font-size: calc(22px * var(--fs-scale));
  }
  .sub {
    margin: var(--sp-1) 0 var(--sp-4);
  }
</style>
