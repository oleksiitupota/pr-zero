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

  function accept(result: Awaited<ReturnType<typeof commands.getSettings>>) {
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    settings = result.data;
    pollInterval = result.data.pollIntervalSecs;
    language = result.data.reviewLanguage;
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
    };
    accept(await commands.updateSettings({ ...empty, ...patch }));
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
