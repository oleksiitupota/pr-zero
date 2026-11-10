<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import type { AppError, PrLookup, PullRequest, RunId } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type Props = { onopen: (runId: RunId) => void };
  const { onopen }: Props = $props();

  const stateKey: Record<PullRequest['state'], MessageKey> = {
    open: 'prStateOpen',
    closed: 'prStateClosed',
    merged: 'prStateMerged',
  };

  let url = $state('');
  let lookup = $state<PrLookup | null>(null);
  let clonePath = $state('');
  let selectedRoles = $state<string[]>([]);
  let busy = $state<'lookup' | 'start' | null>(null);
  let error = $state<AppError | null>(null);

  async function find(event: SubmitEvent) {
    event.preventDefault();
    busy = 'lookup';
    error = null;
    lookup = null;
    const result = await commands.lookupPr(url);
    busy = null;
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    lookup = result.data;
    clonePath = result.data.clonePath ?? '';
    selectedRoles = result.data.roles.map((role) => role.id);
  }

  async function start() {
    if (!lookup) {
      return;
    }
    busy = 'start';
    error = null;
    const result = await commands.startReview({
      pr: lookup.pullRequest.pr,
      mode: 'standard',
      roleIds: selectedRoles,
      clonePath: clonePath.trim() === '' ? null : clonePath.trim(),
    });
    busy = null;
    if (result.status === 'ok') {
      onopen(result.data.id);
      return;
    }
    error = result.error;
    // A failed preparation still leaves a run with the reason; show it.
    if (result.error.kind === 'prepareFailed' && result.error.runId) {
      onopen(result.error.runId);
    }
  }
</script>

<section>
  <h2>{t('urlTitle')}</h2>
  <form onsubmit={find}>
    <input
      type="url"
      bind:value={url}
      placeholder={t('urlPlaceholder')}
      aria-label={t('urlTitle')}
      autocomplete="off"
      spellcheck="false"
      required
    />
    <button type="submit" disabled={busy !== null}>{busy === 'lookup' ? t('urlLooking') : t('urlLookup')}</button>
  </form>

  {#if lookup}
    {@const pr = lookup.pullRequest}
    <div class="card">
      <p class="title">{pr.title}</p>
      <p class="meta">
        {pr.pr.owner}/{pr.pr.repo} #{pr.pr.number} · {t('prBy')}
        {pr.author} · {t(stateKey[pr.state])}{pr.isDraft ? ` · ${t('prDraft')}` : ''} · +{pr.additions}/-{pr.deletions}
        · {pr.changedFiles}
        {t('prFiles')}
      </p>

      {#if lookup.activeRun}
        {@const activeRun = lookup.activeRun}
        <p class="notice">{t('activeRunNotice')}</p>
        <button type="button" onclick={() => onopen(activeRun.id)}>{t('openRun')}</button>
      {:else}
        <label>
          <span>{t('cloneLabel')}</span>
          <input type="text" bind:value={clonePath} placeholder={t('clonePlaceholder')} spellcheck="false" />
        </label>
        <p class="hint">{t('cloneHint')}</p>

        <fieldset>
          <legend>{t('rolesLabel')}</legend>
          {#each lookup.roles as role (role.id)}
            <label class="role">
              <input type="checkbox" value={role.id} bind:group={selectedRoles} />
              <span>{role.title}</span>
              <span class="hint">{role.description}</span>
            </label>
          {/each}
        </fieldset>

        <button
          type="button"
          class="primary"
          onclick={start}
          disabled={busy !== null || selectedRoles.length === 0 || clonePath.trim() === ''}
        >
          {busy === 'start' ? t('starting') : t('startReview')}
        </button>
      {/if}
    </div>
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: 10px;
  }

  h2 {
    margin: 0;
    font-size: 15px;
  }

  form {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 8px;
  }

  .card {
    display: grid;
    gap: 8px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }

  .title {
    margin: 0;
    font-weight: 600;
  }

  .meta,
  .hint,
  .notice {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  label {
    display: grid;
    gap: 4px;
  }

  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 4px;
  }

  legend {
    padding: 0;
    margin-bottom: 4px;
  }

  .role {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .primary {
    justify-self: start;
  }
</style>
