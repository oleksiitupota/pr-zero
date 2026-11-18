<script lang="ts">
  import { untrack } from 'svelte';
  import { t } from '../../lib/i18n';
  import type { JiraSettings } from '../../lib/types';

  type Props = {
    jira: JiraSettings;
    onsave: (jira: JiraSettings) => void;
  };
  const { jira, onsave }: Props = $props();

  let draft = $state<JiraSettings>({ enabled: false, serverName: '', serverUrl: '', site: '' });
  // Saving another setting hands back the same block; only a real change restarts the editing.
  const stored = $derived(JSON.stringify(jira));
  $effect(() => {
    void stored;
    draft = untrack(() => ({ ...jira }));
  });
  const changed = $derived(JSON.stringify(draft) !== stored);
</script>

<div class="card group">
  <p class="section-title">{t('jiraTitle')}</p>
  <p class="hint">{t('jiraHint')}</p>
  <label class="check">
    <input type="checkbox" bind:checked={draft.enabled} />
    <span>{t('jiraEnabled')}</span>
  </label>
  <label class="field">
    <span>{t('jiraSite')}</span>
    <input type="text" bind:value={draft.site} spellcheck="false" />
    <span class="hint">{t('jiraSiteHint')}</span>
  </label>
  <div class="pair">
    <label class="field">
      <span>{t('jiraServerName')}</span>
      <input type="text" bind:value={draft.serverName} spellcheck="false" />
    </label>
    <label class="field">
      <span>{t('jiraServerUrl')}</span>
      <input type="text" bind:value={draft.serverUrl} spellcheck="false" />
    </label>
  </div>
  <p class="hint">{t('jiraServerHint')}</p>
  <div class="actions">
    <button type="button" class="primary" disabled={!changed} onclick={() => onsave(draft)}>
      {t('jiraSave')}
    </button>
    <button type="button" class="ghost" disabled={!changed} onclick={() => (draft = { ...jira })}>
      {t('jiraUndo')}
    </button>
  </div>
</div>

<style>
  .group {
    display: grid;
    gap: 12px;
  }

  .actions {
    display: flex;
    align-items: center;
    gap: 8px;
    flex-wrap: wrap;
  }

  .pair {
    display: grid;
    grid-template-columns: 1fr 1fr;
    align-items: start;
    gap: 8px;
  }

  .field {
    display: grid;
    align-content: start;
    gap: 4px;
  }

  .check {
    display: flex;
    gap: 8px;
    align-items: baseline;
  }

  .check input {
    padding: 0;
  }
</style>
