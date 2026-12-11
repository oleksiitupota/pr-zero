<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { t } from '../../lib/i18n';
  import type { AppError, Effort, Settings, SettingsPatch } from '../../lib/types';
  import ChooseFolder from '../../shared/components/ChooseFolder.svelte';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import ModesCard from '../roles/ModesCard.svelte';
  import PresetsCard from '../roles/PresetsCard.svelte';
  import RolesCard from '../roles/RolesCard.svelte';
  import SeverityLevelsCard from './SeverityLevelsCard.svelte';
  import JiraCard from './JiraCard.svelte';
  import LanguagePicker from '../../shared/components/LanguagePicker.svelte';
  import { LOCALES, locale } from '../../lib/i18n/locale.svelte';
  import EditorPicker from '../../shared/components/EditorPicker.svelte';
  import EffortPicker from '../../shared/components/EffortPicker.svelte';
  import ModelPicker from '../../shared/components/ModelPicker.svelte';
  import { appearance, type Theme } from '../../lib/stores/appearance.svelte';
  import type { MessageKey } from '../../lib/i18n/en';

  type Props = { onsetup: () => void };
  const { onsetup }: Props = $props();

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
  let model = $state('');
  let effort = $state<Effort>('auto');
  let instructions = $state('');
  let readingLanguage = $state('');
  let editor = $state('');
  let finding = $state(false);

  type Tab = 'general' | 'reviews' | 'roles' | 'levels' | 'computer';
  type TabOption = { id: Tab; label: MessageKey };
  const TABS: TabOption[] = [
    { id: 'general', label: 'settingsTabGeneral' },
    { id: 'reviews', label: 'settingsGroupReviews' },
    { id: 'roles', label: 'settingsTabRoles' },
    { id: 'levels', label: 'levelsTitle' },
    { id: 'computer', label: 'settingsTabComputer' },
  ];
  let tab = $state<Tab>('general');

  type ThemeOption = { value: Theme; label: MessageKey };
  const THEMES: ThemeOption[] = [
    { value: 'system', label: 'themeSystem' },
    { value: 'light', label: 'themeLight' },
    { value: 'dark', label: 'themeDark' },
  ];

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
    model = result.data.model ?? '';
    effort = result.data.effort;
    instructions = result.data.instructions;
    readingLanguage = result.data.readingLanguage ?? '';
    editor = result.data.editor ?? '';
    error = null;
  }

  $effect(() => {
    void commands.getSettings().then(accept);
  });

  async function save(patch: Partial<SettingsPatch>) {
    saved = false;
    const empty: SettingsPatch = {
      showDrafts: null,
      showApprovedUpdates: null,
      includeTeamRequests: null,
      pollIntervalSecs: null,
      reviewLanguage: null,
      forgetClone: null,
      repoFilter: null,
      gitPath: null,
      ghPath: null,
      agentPath: null,
      model: null,
      effort: null,
      instructions: null,
      presets: null,
      readingLanguage: null,
      editor: null,
      severityLevels: null,
      resetSeverityLevels: null,
      jira: null,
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
  <div class="top">
    <div>
      <h1 class="page-title">{t('settingsTitle')}</h1>
      <p class="hint">{t('settingsSubtitle')}</p>
    </div>
    {#if saved}<span class="pill ok" role="status">{t('settingsSaved')}</span>{/if}
  </div>

  {#if settings}
    <div class="tabs" role="tablist">
      {#each TABS as option (option.id)}
        <button
          type="button"
          role="tab"
          id="settings-tab-{option.id}"
          aria-selected={tab === option.id}
          aria-controls="settings-panel-{option.id}"
          data-stand="settings-{option.id}"
          onclick={() => (tab = option.id)}
        >
          {t(option.label)}
        </button>
      {/each}
    </div>

    <!-- Every panel stays mounted, so a half-typed role or level survives a look at another tab. -->
    <div class="panel" role="tabpanel" id="settings-panel-general" aria-labelledby="settings-tab-general" hidden={tab !== 'general'}>
    <div class="card group">
      <p class="section-title">{t('settingsGroupLook')}</p>
      <div class="field">
        <label for="settings-ui-language">{t('settingsUiLanguage')}</label>
        <select
          id="settings-ui-language"
          class="medium"
          value={locale.code}
          onchange={(event) => locale.set(event.currentTarget.value)}
        >
          {#each LOCALES as option (option.code)}
            <option value={option.code}>{option.name}</option>
          {/each}
        </select>
        <span class="hint">{t('settingsUiLanguageHint')}</span>
      </div>
      <div class="field">
        <span id="theme-label">{t('settingsTheme')}</span>
        <div class="segmented" role="radiogroup" aria-labelledby="theme-label">
          {#each THEMES as option (option.value)}
            <button
              type="button"
              role="radio"
              aria-checked={appearance.theme === option.value}
              onclick={() => appearance.set({ theme: option.value })}
            >
              {t(option.label)}
            </button>
          {/each}
        </div>
      </div>
      <label class="check">
        <input
          type="checkbox"
          checked={appearance.compact}
          onchange={(event) => appearance.set({ compact: event.currentTarget.checked })}
        />
        <span>{t('settingsCompact')}</span>
      </label>
      <p class="hint">{t('settingsLookHint')}</p>
    </div>

    <div class="card group">
      <p class="section-title">{t('settingsGroupInbox')}</p>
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
          checked={settings.showApprovedUpdates}
          onchange={(event) => save({ showApprovedUpdates: event.currentTarget.checked })}
        />
        <span>{t('settingsApprovedUpdates')}</span>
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
        <input
          class="short"
          type="number"
          min="60"
          step="30"
          bind:value={pollInterval}
          onchange={() => save({ pollIntervalSecs: pollInterval })}
        />
        <span class="hint">{t('settingsPollHint')}</span>
      </label>
      <label class="field">
        <span>{t('settingsRepoFilter')}</span>
        <textarea
          rows="3"
          bind:value={repoFilter}
          spellcheck="false"
          onchange={() => save({ repoFilter: repoFilter.split('\n') })}
        ></textarea>
        <span class="hint">{t('settingsRepoFilterHint')}</span>
      </label>
    </div>
    </div>

    <div class="panel" role="tabpanel" id="settings-panel-reviews" aria-labelledby="settings-tab-reviews" hidden={tab !== 'reviews'}>
    <div class="card group">
      <p class="section-title">{t('settingsGroupReviews')}</p>
      <div class="field">
        <label for="settings-language">{t('settingsLanguage')}</label>
        <LanguagePicker
          id="settings-language"
          bind:value={language}
          onchange={(next) => save({ reviewLanguage: next })}
        />
        <span class="hint">{t('settingsLanguageHint')}</span>
      </div>
      <div class="field">
        <label for="settings-reading-language">{t('settingsReadingLanguage')}</label>
        <LanguagePicker
          id="settings-reading-language"
          bind:value={readingLanguage}
          emptyLabel={t('settingsReadingSame')}
          onchange={(next) => save({ readingLanguage: next })}
        />
        <span class="hint">{t('settingsReadingHint')}</span>
      </div>
      <div class="field">
        <label for="settings-model">{t('settingsModel')}</label>
        <ModelPicker id="settings-model" bind:value={model} onchange={(next) => save({ model: next })} />
        <span class="hint">{t('settingsModelHint')}</span>
      </div>
      <div class="field">
        <label for="settings-effort">{t('settingsEffort')}</label>
        <EffortPicker id="settings-effort" bind:value={effort} onchange={(next) => save({ effort: next })} />
        <span class="hint">{t('settingsEffortHint')}</span>
      </div>
      <label class="field">
        <span>{t('settingsInstructions')}</span>
        <textarea rows="4" bind:value={instructions} onchange={() => save({ instructions })}></textarea>
        <span class="hint">{t('settingsInstructionsHint')}</span>
      </label>
      <p class="hint">{t('settingsTerminalHint')}</p>
    </div>

    {#if settings.jira}
      <JiraCard jira={settings.jira} onsave={(jira) => save({ jira })} />
    {/if}
    </div>

    <div class="panel" role="tabpanel" id="settings-panel-roles" aria-labelledby="settings-tab-roles" hidden={tab !== 'roles'}>
    <RolesCard />

    <PresetsCard presets={settings.presets ?? []} onsave={(presets) => save({ presets })} />

    <ModesCard />
    </div>

    <div class="panel" role="tabpanel" id="settings-panel-levels" aria-labelledby="settings-tab-levels" hidden={tab !== 'levels'}>
    <SeverityLevelsCard
      levels={settings.severityLevels ?? []}
      onsave={(severityLevels) => save({ severityLevels })}
      onreset={() => save({ resetSeverityLevels: true })}
    />
    </div>

    <div class="panel" role="tabpanel" id="settings-panel-computer" aria-labelledby="settings-tab-computer" hidden={tab !== 'computer'}>
    <div class="card group">
      <p class="section-title">{t('settingsGroupCode')}</p>
      <p class="hint">{t('settingsCodeHint')}</p>
      <label class="field">
        <span>{t('settingsClonesRoot')}</span>
        <span class="row">
          <input type="text" bind:value={clonesRoot} spellcheck="false" />
          <ChooseFolder onpick={(path) => (clonesRoot = path)} disabled={finding} />
          <button type="button" onclick={findClones} disabled={finding || clonesRoot.trim() === ''}>
            {finding ? t('settingsFinding') : t('settingsFindClones')}
          </button>
        </span>
        <span class="hint">{t('settingsClonesRootHint')}</span>
      </label>
      <div class="field">
        <span>{t('settingsClones')}</span>
        {#each Object.entries(settings.clones) as [repo, path] (repo)}
          <div class="clone">
            <span class="repo">{repo}</span>
            <span class="mono path">{path}</span>
            <button type="button" class="ghost" onclick={() => save({ forgetClone: repo })}>{t('settingsForget')}</button>
          </div>
        {:else}
          <span class="hint">{t('settingsNoClones')}</span>
        {/each}
      </div>
      <div class="field">
        <label for="settings-editor">{t('settingsEditor')}</label>
        <EditorPicker id="settings-editor" bind:value={editor} onchange={(next) => save({ editor: next })} />
        <span class="hint">{t('settingsEditorHint')}</span>
      </div>
    </div>

    <div class="card group">
      <p class="section-title">{t('settingsTools')}</p>
      <p class="hint">{t('settingsToolsHint')}</p>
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
      <button type="button" class="setup" onclick={onsetup}>{t('settingsSetup')}</button>
    </div>
    </div>
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}
</section>

<style>
  .segmented {
    display: inline-flex;
    justify-self: start;
  }

  .segmented button {
    border-radius: 0;
    margin-left: -1px;
  }

  .segmented button:first-child {
    border-radius: var(--radius-sm) 0 0 var(--radius-sm);
  }

  .segmented button:last-child {
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
  }

  .segmented button[aria-checked='true'] {
    position: relative;
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--accent);
    font-weight: 600;
  }

  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
    max-width: 720px;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 2px 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    border: none;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    margin-bottom: -1px;
    padding: 6px 12px;
    background: none;
    color: var(--muted);
  }

  .tabs button:hover {
    color: var(--fg);
  }

  .tabs button[aria-selected='true'] {
    border-bottom-color: var(--accent);
    color: var(--fg);
    font-weight: 600;
  }

  .panel {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 14px;
  }

  .panel[hidden] {
    display: none;
  }

  .top {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
  }

  .group {
    display: grid;
    gap: 12px;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .check input {
    padding: 0;
  }

  .field {
    display: grid;
    gap: 4px;
  }

  .short {
    width: 110px;
  }

  .medium {
    width: 240px;
  }

  .row {
    display: grid;
    grid-template-columns: 1fr;
    grid-auto-flow: column;
    grid-auto-columns: auto;
    gap: 8px;
  }

  .tool {
    display: grid;
    grid-template-columns: 60px 1fr;
    gap: 8px;
    align-items: center;
  }

  .clone {
    display: grid;
    grid-template-columns: minmax(120px, auto) 1fr auto;
    gap: 10px;
    align-items: center;
    padding: 2px 0;
  }

  .repo {
    font-weight: 600;
  }

  .path {
    color: var(--muted);
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .setup {
    justify-self: start;
  }

  textarea {
    background: var(--bg);
  }
</style>
