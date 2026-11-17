<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t, tv } from '../../lib/i18n';
  import { errorKey } from '../../lib/i18n/labels';
  import type { AppError } from '../../lib/types';

  type Props = { error: AppError };
  const { error }: Props = $props();
</script>

<div class="notice" role="alert">
  <p>{t(errorKey[error.kind])}</p>
  {#if error.kind === 'ssoRequired' && error.organization}
    {@const organization = error.organization}
    <p>
      <button type="button" onclick={() => commands.openInBrowser(`https://github.com/orgs/${organization}/sso`)}>
        {tv('ssoAuthorize', organization)}
      </button>
    </p>
  {/if}
  {#if error.kind === 'prepareFailed' || error.kind === 'internal' || error.kind === 'hostFailed' || error.kind === 'rejected' || error.kind === 'badSeverityLevels'}
    <details>
      <summary>{t('errorDetails')}</summary>
      <pre>{error.message}</pre>
    </details>
  {/if}
</div>

<style>
  .notice {
    border: 1px solid var(--danger);
    border-radius: 6px;
    padding: 8px 10px;
  }

  p {
    margin: 0;
  }

  details {
    margin-top: 6px;
    color: var(--muted);
  }

  pre {
    margin: 6px 0 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: var(--mono);
    font-size: 12px;
  }
</style>
