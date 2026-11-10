<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';
  import type { AppError, Settings, SettingsPatch } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';

  type Props = { onback: () => void; onsetup: () => void };
  const { onback, onsetup }: Props = $props();

  let settings = $state<Settings | null>(null);
  let error = $state<AppError | null>(null);
  let saved = $state(false);
  let pollInterval = $state(0);
  let language = $state('');
  let clonesRoot = $state('');
  let repoFilter = $state('');
  let gitPath = $state('');
  let ghPath = $state('');
  let agentPath = $state('');
  let finding = $state(false);

  function accept(result: Awaited<ReturnType<typeof commands.getSettings>>) {
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    settings = result.data;
    pollInterval = result.data.pollIntervalSecs;
    language = result.data.reviewLanguage;
    clonesRoot = result.data.clonesRoot ?? '';
    repoFilter = result.data.repoFilter.join('\n');
    gitPath = result.data.gitPath ?? '';
    ghPath = result.data.ghPath ?? '';
    agentPath = result.data.agents[0]?.bin ?? '';
    error = null;
  }

  $effect(() => {
    void commands.getSettings().then(accept);
  });

  async function save(patch: Partial<SettingsPatch>) {
    saved = false;
    const empty: SettingsPatch = {
      showDrafts: null,
      includeTeamRequests: null,
      pollIntervalSecs: null,
      reviewLanguage: null,
      forgetClone: null,
      repoFilter: null,
      gitPath: null,
      ghPath: null,
      agentPath: null,
    };
    accept(await commands.updateSettings({ ...empty, ...patch }));
    saved = error === null;
  }

  async function findClones() {
    saved = false;
    finding = true;
    accept(await commands.discoverClones(clonesRoot));
    finding = false;
    saved = error === null;
  }
</script>

<section>
  <button type="button" class="back" onclick={onback}>← {t('back')}</button>
  <h2>{t('settingsTitle')}</h2>

  {#if settings}
    <label class="check">
      <input
        type="checkbox"
        checked={settings.showDrafts}
        onchange={(event) => save({ showDrafts: event.currentTarget.checked })}
      />
      <span>{t('settingsShowDrafts')}</span>
    </label>
    <label class="check">
      <input
        type="checkbox"
        checked={settings.includeTeamRequests}
        onchange={(event) => save({ includeTeamRequests: event.currentTarget.checked })}
      />
      <span>{t('settingsTeamRequests')}</span>
    </label>

    <label class="field">
      <span>{t('settingsPollInterval')}</span>
      <input type="number" min="60" step="30" bind:value={pollInterval} onchange={() => save({ pollIntervalSecs: pollInterval })} />
      <span class="hint">{t('settingsPollHint')}</span>
    </label>

    <label class="field">
      <span>{t('settingsLanguage')}</span>
      <input type="text" bind:value={language} onchange={() => save({ reviewLanguage: language })} />
    </label>

    <div class="field">
      <span>{t('settingsClones')}</span>
      {#each Object.entries(settings.clones) as [repo, path] (repo)}
        <div class="clone">
          <span class="repo">{repo}</span>
          <span class="path">{path}</span>
          <button type="button" onclick={() => save({ forgetClone: repo })}>{t('settingsForget')}</button>
        </div>
      {:else}
        <span class="hint">{t('settingsNoClones')}</span>
      {/each}
    </div>

    <label class="field">
      <span>{t('settingsClonesRoot')}</span>
      <span class="row">
        <input type="text" bind:value={clonesRoot} spellcheck="false" />
        <button type="button" onclick={findClones} disabled={finding || clonesRoot.trim() === ''}>
          {finding ? t('settingsFinding') : t('settingsFindClones')}
        </button>
      </span>
      <span class="hint">{t('settingsClonesRootHint')}</span>
    </label>

    <label class="field">
      <span>{t('settingsRepoFilter')}</span>
      <textarea rows="3" bind:value={repoFilter} spellcheck="false" onchange={() => save({ repoFilter: repoFilter.split('\n') })}
      ></textarea>
      <span class="hint">{t('settingsRepoFilterHint')}</span>
    </label>

    <div class="field">
      <span>{t('settingsTools')}</span>
      <label class="tool">
        <span>{t('settingsToolGit')}</span>
        <input type="text" bind:value={gitPath} spellcheck="false" onchange={() => save({ gitPath })} />
      </label>
      <label class="tool">
        <span>{t('settingsToolGh')}</span>
        <input type="text" bind:value={ghPath} spellcheck="false" onchange={() => save({ ghPath })} />
      </label>
      <label class="tool">
        <span>{t('settingsToolAgent')}</span>
        <input type="text" bind:value={agentPath} spellcheck="false" onchange={() => save({ agentPath })} />
      </label>
      <span class="hint">{t('settingsToolsHint')}</span>
    </div>

    <button type="button" class="back" onclick={onsetup}>{t('settingsSetup')}</button>

    {#if saved}<p class="hint" role="status">{t('settingsSaved')}</p>{/if}
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: 14px;
    max-width: 640px;
  }

  .back {
    justify-self: start;
  }

  h2 {
    margin: 0;
    font-size: 16px;
  }

  .row {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 8px;
  }

  .tool {
    display: grid;
    grid-template-columns: 60px 1fr;
    gap: 8px;
    align-items: baseline;
  }

  textarea {
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 6px 8px;
    resize: vertical;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .field {
    display: grid;
    gap: 4px;
    justify-items: start;
  }

  .field input {
    min-width: 220px;
  }

  .clone {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 10px;
    align-items: baseline;
    justify-self: stretch;
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 6px 10px;
  }

  .repo {
    font-weight: 600;
  }

  .path {
    font-family: var(--mono);
    font-size: 12px;
    color: var(--muted);
    overflow-wrap: anywhere;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
</style>
