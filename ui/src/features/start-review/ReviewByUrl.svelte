<script lang="ts" module>
  /** A link handed over from another screen; the nonce makes a repeated click count. */
  export type ReviewRequest = { url: string; nonce: number };
</script>

<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t, tn } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { modeKey } from '../../lib/i18n/labels';
  import type { AppError, Effort, Mode, OwnPreset, PreviewFile, PrRef, StartReviewRequest, PrLookup, PullRequest, ReviewOptions, RoleLayer, RunId } from '../../lib/types';
  import ChooseFolder from '../../shared/components/ChooseFolder.svelte';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import EffortPicker from '../../shared/components/EffortPicker.svelte';
  import ModelPicker from '../../shared/components/ModelPicker.svelte';
  import { tip } from '../../shared/actions/tooltip';
  import InfoTip from '../../shared/components/InfoTip.svelte';

  type Props = { onopen: (runId: RunId) => void; onback: () => void; request: ReviewRequest | null };
  const { onopen, onback, request }: Props = $props();
  type Busy = 'lookup' | 'options' | 'preview' | 'start' | null;

  const stateKey: Record<PullRequest['state'], MessageKey> = {
    open: 'prStateOpen',
    closed: 'prStateClosed',
    merged: 'prStateMerged',
  };
  const modeAbout: Record<Mode, MessageKey> = {
    quick: 'modeQuickAbout',
    standard: 'modeStandardAbout',
    deep: 'modeDeepAbout',
    're-review': 'modeReReviewAbout',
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
  let model = $state('');
  let effort = $state<Effort>('auto');
  let preview = $state<PreviewFile[] | null>(null);
  /** The name of the chosen preset of the user's own; none for a built-in mode. */
  let preset = $state<string | null>(null);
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

  async function find() {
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
    model = result.data.defaultModel ?? '';
    effort = result.data.defaultEffort;
    chooseMode(result.data.suggestedMode);
  }

  function reReviewHint(offer: NonNullable<ReviewOptions['reReview']>): string {
    const comments = tn('reReviewComments', offer.previousComments);
    if (!offer.changesKnown) {
      return `${t('reReviewRewritten')} · ${comments}`;
    }
    return `${t('reReviewKnown')}: ${tn('reReviewRanges', offer.changedRanges)} · ${comments}`;
  }

  function chooseMode(next: Mode) {
    mode = next;
    preset = null;
    selectedRoles = options?.presets.find((builtIn) => builtIn.mode === next)?.roleIds ?? [];
    model = options?.defaultModel ?? '';
    effort = options?.defaultEffort ?? 'auto';
  }

  /** A preset only fills the dialog in; everything can still be changed before the start. */
  function choosePreset(own: OwnPreset) {
    mode = own.mode;
    preset = own.name;
    selectedRoles = [...own.roleIds];
    model = own.model ?? '';
    effort = own.effort;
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

  function startRequest(pr: PrRef): StartReviewRequest {
    return { pr, mode, roleIds: selectedRoles, clonePath: null, model: model.trim() || null, effort, preset };
  }

  async function showPreview() {
    if (!lookup) {
      return;
    }
    busy = 'preview';
    error = null;
    const result = await commands.previewPrompt(startRequest(lookup.pullRequest.pr));
    busy = null;
    if (result.status === 'ok') {
      preview = result.data;
    } else {
      error = result.error;
    }
  }

  async function start() {
    if (!lookup) {
      return;
    }
    busy = 'start';
    error = null;
    preview = null;
    const result = await commands.startReview(startRequest(lookup.pullRequest.pr));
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
  <button type="button" class="ghost back" onclick={onback}>← {t('back')}</button>
  <div>
    <h1 class="page-title">{t('startTitle')}</h1>
    <p class="hint">{t('startSubtitle')}</p>
  </div>

  {#if busy === 'lookup'}
    <p class="hint">{t('urlLooking')}</p>
  {/if}

  {#if lookup}
    {@const pr = lookup.pullRequest}
    <div class="card pr">
      <p class="title">{pr.title}</p>
      <p class="hint">
        {pr.pr.owner}/{pr.pr.repo} #{pr.pr.number} · {t('prBy')}
        {pr.author} · {t(stateKey[pr.state])}{pr.isDraft ? ` · ${t('prDraft')}` : ''}
      </p>
      <p class="pills">
        <span class="pill" use:tip={t('sizeHint')}>+{pr.additions} −{pr.deletions} · {tn('prFiles', pr.changedFiles)}</span>
        {#if options}
          {@const diff = options.smartDiff}
          <span class="pill" use:tip={t('diffHint')}>
            {diff.core}
            {t('diffCore')} · {diff.wiring}
            {t('diffWiring')} · {diff.boilerplate}
            {t('diffBoilerplate')}
          </span>
          {#if diff.large}<span class="pill warn" use:tip={t('diffLargeHint')}>{t('diffLarge')}</span>{/if}
        {/if}
      </p>
    </div>

    {#if lookup.activeRun}
      {@const activeRun = lookup.activeRun}
      <div class="notice">
        <p><strong>{t('activeRunNotice')}</strong></p>
        <div class="choices">
          <button type="button" class="primary" onclick={() => onopen(activeRun.id)}>{t('openRun')}</button>
          <button type="button" onclick={() => replace(activeRun.id)} disabled={busy !== null}>
            {t('abandonAndStart')}
          </button>
        </div>
      </div>
    {:else if options}
      <fieldset>
        <legend>{t('modeLabel')}</legend>
        <div class="modes">
          {#each options.presets as builtIn (builtIn.mode)}
            <label class="mode card" class:chosen={preset === null && mode === builtIn.mode}>
              <input type="radio" name="mode" checked={preset === null && mode === builtIn.mode} onchange={() => chooseMode(builtIn.mode)} />
              <span class="mode-name">
                {t(modeKey[builtIn.mode])}
                {#if options.suggestedMode === builtIn.mode}<span class="pill accent" use:tip={t('modeSuggestedHint')}>{t('modeSuggested')}</span>{/if}
              </span>
              <span class="hint">{t(modeAbout[builtIn.mode])}</span>
            </label>
          {/each}
          {#each options.ownPresets as own (own.name)}
            <label class="mode card" class:chosen={preset === own.name}>
              <input type="radio" name="mode" checked={preset === own.name} onchange={() => choosePreset(own)} />
              <span class="mode-name">
                {own.name}
                <span class="pill">{t(own.sequential ? 'presetSteps' : 'roleLayerPersonal')}</span>
              </span>
              <span class="hint">{tn('passes', own.roleIds.length)}</span>
            </label>
          {/each}
        </div>
        {#if options.reReview}
          <p class="hint">{reReviewHint(options.reReview)}</p>
        {/if}
      </fieldset>

      <fieldset>
        <legend>{t('rolesLabel')}</legend>
        <p class="hint">{t('rolesHint')}</p>
        <div class="roles card">
          {#each options.roles as role (role.id)}
            {@const layer = layerKey[role.layer]}
            <label class="role" class:unavailable={!role.available}>
              <input type="checkbox" value={role.id} bind:group={selectedRoles} disabled={!role.available} />
              <span class="role-text">
                <span class="role-name">
                  {role.title}
                  {#if layer}<span class="pill">{t(layer)}</span>{/if}
                  {#if role.matches > 0}<span class="pill accent" use:tip={t('roleMatchesHint')}>{tn('roleMatches', role.matches)}</span>{/if}
                </span>
                <span class="hint">{role.available ? role.description : t('roleUnavailable')}</span>
              </span>
            </label>
          {/each}
        </div>
        {#if options.skippedRoleFiles.length > 0}
          <p class="hint">{t('skippedRoleFiles')} {options.skippedRoleFiles.join(', ')}</p>
        {/if}
      </fieldset>

      <div class="start card">
        <div>
          <p><strong>{tn('passes', selectedRoles.length)}</strong> <InfoTip text={t('passesHint')} /></p>
          <p class="hint">{t('startHint')}</p>
        </div>
        <div class="model">
          <label for="run-model" class="hint">{t('modelLabel')}</label>
          <InfoTip text={t('modelHint')} />
          <ModelPicker id="run-model" bind:value={model} />
          <label for="run-effort" class="hint">{t('effortLabel')}</label>
          <InfoTip text={t('effortHint')} />
          <EffortPicker id="run-effort" bind:value={effort} />
        </div>
        <button
          type="button"
          class="ghost"
          title={t('previewPromptHint')}
          onclick={showPreview}
          disabled={busy !== null || selectedRoles.length === 0}
        >
          {busy === 'preview' ? t('previewPromptLoading') : t('previewPrompt')}
        </button>
        <button type="button" class="primary" onclick={start} disabled={busy !== null || selectedRoles.length === 0}>
          {busy === 'start' ? t('starting') : t('startReview')}
        </button>
      </div>
      {#if preview}
        <div class="card preview">
          <div class="preview-top">
            <p class="section-title">{t('previewPromptTitle')}</p>
            <button type="button" class="ghost" onclick={() => (preview = null)}>{t('previewPromptClose')}</button>
          </div>
          {#each preview as file, index (file.path)}
            <details open={index === 0}>
              <summary class="mono">{file.path}</summary>
              <pre class="mono">{file.content}</pre>
            </details>
          {/each}
        </div>
      {/if}
    {:else if busy === 'options'}
      <p class="hint">{t('cloneChecking')}</p>
    {:else}
      <div class="card clone">
        <label for="clone-path"><strong>{t('cloneLabel')}</strong></label>
        <p class="hint">{t('cloneHint')}</p>
        <div class="clone-row">
          <input id="clone-path" type="text" bind:value={clonePath} placeholder={t('clonePlaceholder')} spellcheck="false" />
          <ChooseFolder onpick={(path) => (clonePath = path)} disabled={busy !== null} />
          <button
            type="button"
            class="primary"
            onclick={() => loadOptions(clonePath.trim())}
            disabled={busy !== null || clonePath.trim() === ''}
          >
            {t('cloneContinue')}
          </button>
        </div>
      </div>
    {/if}
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: 16px;
    max-width: 820px;
  }

  .back {
    justify-self: start;
    padding: 2px 6px;
  }

  .pr {
    display: grid;
    gap: 4px;
  }

  .title {
    font-weight: 650;
    font-size: 15px;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 4px;
  }

  fieldset {
    border: 0;
    padding: 0;
    margin: 0;
    display: grid;
    gap: 8px;
  }

  legend {
    padding: 0;
    margin-bottom: 6px;
    font-weight: 650;
    font-size: 15px;
  }

  .modes {
    display: grid;
    grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
    gap: 8px;
  }

  .mode {
    display: grid;
    gap: 4px;
    cursor: pointer;
    padding: 10px 12px;
  }

  .mode input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .mode.chosen {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .mode-name {
    display: flex;
    gap: 6px;
    align-items: center;
    font-weight: 600;
  }

  .roles {
    display: grid;
    gap: 2px;
    padding: 6px 12px;
  }

  .role {
    display: flex;
    gap: 10px;
    align-items: flex-start;
    padding: 6px 0;
    cursor: pointer;
  }

  .role input {
    margin-top: 3px;
    padding: 0;
  }

  .role.unavailable {
    opacity: 0.6;
    cursor: default;
  }

  .role-text {
    display: grid;
    gap: 1px;
  }

  .role-name {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
    font-weight: 600;
  }

  .start {
    display: flex;
    flex-wrap: wrap;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
  }

  .preview {
    display: grid;
    gap: 8px;
  }

  .preview-top {
    display: flex;
    justify-content: space-between;
    align-items: center;
  }

  .preview pre {
    margin: 8px 0 0;
    padding: 12px;
    max-height: 420px;
    overflow: auto;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-size: 12px;
    border: 1px solid var(--border);
    border-radius: var(--radius-sm);
  }

  .preview summary {
    cursor: pointer;
  }

  .model {
    display: flex;
    gap: 8px;
    align-items: center;
    margin-left: auto;
  }

  .clone {
    display: grid;
    gap: 6px;
  }

  .clone-row {
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: 8px;
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
  }
</style>
