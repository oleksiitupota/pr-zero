<script lang="ts" module>
  /** A link handed over from another screen; the nonce makes a repeated click count. */
  export type ReviewRequest = { url: string; nonce: number };
</script>

<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { modeKey } from '../../lib/i18n/labels';
  import type { AppError, Mode, PrLookup, PullRequest, ReviewOptions, RoleLayer, RunId } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type Props = { onopen: (runId: RunId) => void; request: ReviewRequest | null };
  const { onopen, request }: Props = $props();
  type Busy = 'lookup' | 'options' | 'start' | null;

  const stateKey: Record<PullRequest['state'], MessageKey> = {
    open: 'prStateOpen',
    closed: 'prStateClosed',
    merged: 'prStateMerged',
  };
  const layerKey: Partial<Record<RoleLayer, MessageKey>> = {
    repo: 'roleLayerRepo',
    personal: 'roleLayerPersonal',
  };

  let url = $state('');
  let lookup = $state<PrLookup | null>(null);
  let options = $state<ReviewOptions | null>(null);
  let clonePath = $state('');
  let mode = $state<Mode>('standard');
  let selectedRoles = $state<string[]>([]);
  let busy = $state<Busy>(null);
  let error = $state<AppError | null>(null);

  let handledNonce = 0;
  $effect(() => {
    if (request && request.nonce !== handledNonce) {
      handledNonce = request.nonce;
      url = request.url;
      void find();
    }
  });

  async function find(event?: SubmitEvent) {
    event?.preventDefault();
    busy = 'lookup';
    error = null;
    lookup = null;
    options = null;
    const result = await commands.lookupPr(url);
    busy = null;
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    lookup = result.data;
    clonePath = result.data.clonePath ?? '';
    // With a remembered clone there is nothing to ask: go straight to the options.
    if (result.data.clonePath && !result.data.activeRun) {
      await loadOptions(null);
    }
  }

  async function loadOptions(path: string | null) {
    if (!lookup) {
      return;
    }
    busy = 'options';
    error = null;
    const result = await commands.reviewOptions(lookup.pullRequest.pr, path);
    busy = null;
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    options = result.data;
    chooseMode(result.data.suggestedMode);
  }

  function roleHint(role: ReviewOptions['roles'][number]): string {
    const parts = [role.description];
    if (role.matches > 0) {
      parts.push(`${role.matches} ${t('roleMatches')}`);
    }
    if (!role.available) {
      parts.push(t('roleUnavailable'));
    }
    return parts.join(' · ');
  }

  function reReviewHint(offer: NonNullable<ReviewOptions['reReview']>): string {
    const comments = `${offer.previousComments} ${t('reReviewComments')}`;
    if (!offer.changesKnown) {
      return `${t('reReviewRewritten')} · ${comments}`;
    }
    return `${t('reReviewKnown')}: ${offer.changedRanges} ${t('reReviewRanges')} · ${comments}`;
  }

  function chooseMode(next: Mode) {
    mode = next;
    selectedRoles = options?.presets.find((preset) => preset.mode === next)?.roleIds ?? [];
  }

  // The other way out of "one active run per pull request".
  async function replace(runId: RunId) {
    const result = await commands.abandonRun(runId);
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    await find();
  }

  async function start() {
    if (!lookup) {
      return;
    }
    busy = 'start';
    error = null;
    const result = await commands.startReview({
      pr: lookup.pullRequest.pr,
      mode,
      roleIds: selectedRoles,
      clonePath: null,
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
        <p class="hint">{t('activeRunNotice')}</p>
        <div class="choices">
          <button type="button" onclick={() => onopen(activeRun.id)}>{t('openRun')}</button>
          <button type="button" onclick={() => replace(activeRun.id)} disabled={busy !== null}>
            {t('abandonAndStart')}
          </button>
        </div>
      {:else if options}
        {@const diff = options.smartDiff}
        <p class="meta">
          {t('diffCore')}
          {diff.core} · {t('diffWiring')}
          {diff.wiring} · {t('diffBoilerplate')}
          {diff.boilerplate}
          {#if diff.large}· <strong>{t('diffLarge')}</strong>{/if}
        </p>

        <fieldset class="modes">
          <legend>{t('modeLabel')}</legend>
          {#each options.presets as preset (preset.mode)}
            <label class="option">
              <input type="radio" name="mode" checked={mode === preset.mode} onchange={() => chooseMode(preset.mode)} />
              <span>{t(modeKey[preset.mode])}</span>
              {#if options.suggestedMode === preset.mode}<span class="hint">({t('modeSuggested')})</span>{/if}
            </label>
          {/each}
        </fieldset>

        {#if options.reReview}
          <p class="hint">{reReviewHint(options.reReview)}</p>
        {/if}

        <fieldset>
          <legend>{t('rolesLabel')} · {selectedRoles.length} {t('passes')}</legend>
          {#each options.roles as role (role.id)}
            {@const layer = layerKey[role.layer]}
            <label class="option">
              <input type="checkbox" value={role.id} bind:group={selectedRoles} disabled={!role.available} />
              <span>{role.title}</span>
              {#if layer}<span class="tag">{t(layer)}</span>{/if}
              <span class="hint">{roleHint(role)}</span>
            </label>
          {/each}
        </fieldset>

        {#if options.skippedRoleFiles.length > 0}
          <p class="hint">{t('skippedRoleFiles')} {options.skippedRoleFiles.join(', ')}</p>
        {/if}

        <button type="button" class="primary" onclick={start} disabled={busy !== null || selectedRoles.length === 0}>
          {busy === 'start' ? t('starting') : t('startReview')}
        </button>
      {:else}
        <label class="field">
          <span>{t('cloneLabel')}</span>
          <input type="text" bind:value={clonePath} placeholder={t('clonePlaceholder')} spellcheck="false" />
        </label>
        <p class="hint">{t('cloneHint')}</p>
        <button
          type="button"
          class="primary"
          onclick={() => loadOptions(clonePath.trim())}
          disabled={busy !== null || clonePath.trim() === ''}
        >
          {busy === 'options' ? t('cloneChecking') : t('cloneContinue')}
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
    gap: 10px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }

  .title {
    margin: 0;
    font-weight: 600;
  }

  .meta,
  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .field {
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

  .modes {
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
  }

  legend {
    padding: 0;
    margin-bottom: 4px;
    font-weight: 600;
  }

  .option {
    display: flex;
    align-items: baseline;
    gap: 6px;
  }

  .tag {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0 6px;
    font-size: 11px;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }

  .primary {
    justify-self: start;
  }
</style>
