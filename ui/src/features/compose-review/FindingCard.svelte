<script lang="ts">
  import { t } from '../../lib/i18n';
  import { severityKey } from '../../lib/i18n/labels';
  import type { ComposeChange, Decision, FindingView } from '../../lib/types';
  import DiffSnippet from '../../shared/components/DiffSnippet.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';

  type Props = { item: FindingView; editable: boolean; onchange: (change: ComposeChange) => void };
  const { item, editable, onchange }: Props = $props();
  const finding = $derived(item.finding);
  const lines = $derived(
    finding.startLine === finding.endLine ? `${finding.startLine}` : `${finding.startLine}–${finding.endLine}`,
  );

  let editing = $state(false);
  let draft = $state('');

  function decide(decision: Decision) {
    // A second click on the same button takes the decision back.
    onchange({ kind: 'decide', finding: finding.id, decision: item.decision === decision ? 'pending' : decision });
  }

  function toggleEditing() {
    if (editing && draft !== item.body) {
      onchange({ kind: 'editBody', finding: finding.id, body: draft });
    }
    draft = item.body;
    editing = !editing;
  }
</script>

<article class="card {item.decision}">
  <header>
    <span class="pill {finding.severity}">{t(severityKey[finding.severity])}</span>
    <span class="location">{finding.file}:{lines}</span>
    <span class="roles" title={t('foundByHint')}>{finding.roles.join(', ')}</span>
    {#if finding.samePlace}<span class="pill" title={t('samePlaceHint')}>{t('samePlace')}</span>{/if}
  </header>
  <h4>{finding.title}</h4>
  {#if item.snippet.length > 0}
    <DiffSnippet lines={item.snippet} />
  {/if}
  {#if editing}
    <textarea bind:value={draft} rows="6" aria-label={t('findingText')}></textarea>
  {:else}
    <SafeMarkdown source={item.body} />
  {/if}
  {#if finding.suggestedFix}
    <div class="fix">
      <p class="label">{t('suggestedFix')}</p>
      <SafeMarkdown source={finding.suggestedFix} />
    </div>
  {/if}
  {#if editable}
    <footer>
      <button type="button" class="accept" aria-pressed={item.decision === 'accepted'} onclick={() => decide('accepted')}>
        {item.decision === 'accepted' ? `✓ ${t('accepted')}` : t('accept')}
      </button>
      <button type="button" aria-pressed={item.decision === 'dismissed'} onclick={() => decide('dismissed')}>
        {item.decision === 'dismissed' ? `✕ ${t('dismissed')}` : t('dismiss')}
      </button>
      <button type="button" onclick={toggleEditing}>{editing ? t('doneEditing') : t('editText')}</button>
    </footer>
  {:else if item.decision !== 'pending'}
    <p class="label">{item.decision === 'accepted' ? `✓ ${t('accepted')}` : `✕ ${t('dismissed')}`}</p>
  {/if}
</article>

<style>
  article {
    display: grid;
    gap: 8px;
    border-left-width: 3px;
  }

  .accepted {
    border-left-color: var(--ok);
  }

  .dismissed {
    opacity: 0.55;
  }

  header,
  footer {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: baseline;
  }

  header {
    font-size: 12px;
  }

  h4 {
    margin: 0;
    font-size: 14px;
  }

  .pill {
    font-weight: 600;
  }

  .CRITICAL {
    background: var(--danger-bg);
    color: var(--danger);
  }

  .WARNING {
    background: var(--warn-bg);
    color: var(--warn);
  }

  .location {
    font-family: var(--mono);
    overflow-wrap: anywhere;
  }

  .roles,
  .label {
    color: var(--muted);
  }

  .fix {
    border-left: 3px solid var(--border);
    padding-left: 10px;
  }

  .label {
    margin: 0 0 4px;
    font-size: 12px;
  }

  textarea {
    background: var(--bg);
  }

  button[aria-pressed='true'] {
    border-color: var(--muted);
    font-weight: 600;
  }

  .accept[aria-pressed='true'] {
    border-color: var(--ok);
    background: var(--ok-bg);
    color: var(--ok);
  }
</style>
