<script lang="ts">
  import { t, tv } from '../../lib/i18n';
  import { levelName, levelTone } from '../../lib/i18n/labels';
  import type { ComposeChange, Decision, FindingView, SeverityLevel } from '../../lib/types';
  import DiffSnippet from '../../shared/components/DiffSnippet.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';
  import { tip } from '../../shared/actions/tooltip';

  type Props = {
    item: FindingView;
    /** The finding's level in the run; missing only for a level the run does not know. */
    level: SeverityLevel | undefined;
    editable: boolean;
    onchange: (change: ComposeChange) => void;
    onfocus?: () => void;
  };
  const { item, level, editable, onchange, onfocus }: Props = $props();
  const finding = $derived(item.finding);
  const written = $derived(finding.severityWritten);
  const lines = $derived(
    finding.startLine === finding.endLine ? `${finding.startLine}` : `${finding.startLine}–${finding.endLine}`,
  );

  let editing = $state(false);
  /** With a translation, reading starts in it; the published text is one click away. */
  let showOriginal = $state(false);
  const translation = $derived(showOriginal || editing ? null : finding.translation);
  let draft = $state('');

  function decide(decision: Decision) {
    // A second click on the same button takes the decision back.
    onchange({ kind: 'decide', finding: finding.id, decision: item.decision === decision ? 'pending' : decision });
  }

  export function toggleEditing() {
    if (editing && draft !== item.body) {
      onchange({ kind: 'editBody', finding: finding.id, body: draft });
    }
    draft = item.body;
    editing = !editing;
    // Edits change what is published, so they are made on that text.
    showOriginal = showOriginal || editing;
  }
</script>

<article class="card {item.decision}" onfocusin={onfocus} onpointerdown={onfocus}>
  <header>
    {#if level}
      <span class="pill {levelTone(level)}" use:tip={level.description}>{levelName(level)}</span>
    {:else}
      <span class="pill">{finding.severity}</span>
    {/if}
    {#if written !== null}
      <span class="pill">{written === '' ? t('severityWrittenNone') : tv('severityWritten', written)}</span>
    {/if}
    <span class="location">{finding.file}:{lines}</span>
    <span class="roles" use:tip={t('foundByHint')}>{finding.roles.join(', ')}</span>
    {#if finding.samePlace}<span class="pill" use:tip={t('samePlaceHint')}>{t('samePlace')}</span>{/if}
  </header>
  {#if finding.translation}
    <div class="segmented reading">
      <button type="button" aria-pressed={!showOriginal} onclick={() => (showOriginal = false)} disabled={editing}>
        {t('findingTranslation')}
      </button>
      <button type="button" aria-pressed={showOriginal} onclick={() => (showOriginal = true)}>
        {t('findingOriginal')}
      </button>
    </div>
  {/if}
  <h4>{translation?.title ?? finding.title}</h4>
  {#if item.snippet.length > 0}
    <DiffSnippet lines={item.snippet} />
  {/if}
  {#if editing}
    <textarea bind:value={draft} rows="6" aria-label={t('findingText')}></textarea>
  {:else}
    <SafeMarkdown source={translation?.body ?? item.body} />
  {/if}
  {#if finding.suggestedFix}
    <div class="fix">
      <p class="label">{t('suggestedFix')}</p>
      <SafeMarkdown source={translation?.suggestedFix ?? finding.suggestedFix} />
    </div>
  {/if}
  {#if editable}
    <footer>
      <div class="segmented">
        <button
          type="button"
          class="accept"
          aria-pressed={item.decision === 'accepted'}
          use:tip={t('acceptHint')}
          onclick={() => decide('accepted')}>
          {item.decision === 'accepted' ? `✓ ${t('accepted')}` : t('accept')}
        </button>
        <button
          type="button"
          class="dismiss"
          aria-pressed={item.decision === 'dismissed'}
          use:tip={t('dismissHint')}
          onclick={() => decide('dismissed')}>
          {item.decision === 'dismissed' ? `✕ ${t('dismissed')}` : t('dismiss')}
        </button>
      </div>
      <button type="button" class="ghost" use:tip={editing ? null : t('editHint')} onclick={toggleEditing}>{editing ? t('doneEditing') : t('editText')}</button>
    </footer>
  {:else if item.decision !== 'pending'}
    <p class="label">{item.decision === 'accepted' ? `✓ ${t('accepted')}` : `✕ ${t('dismissed')}`}</p>
  {/if}
</article>

<style>
  /* A zero-minimum column keeps a wide diff line scrolling inside the card. */
  article {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
    border-left: 3px solid var(--border-strong);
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
    align-items: center;
  }

  header {
    font-size: 12px;
  }

  h4 {
    margin: 0;
    overflow-wrap: anywhere;
    font-size: 15px;
    font-weight: 600;
  }

  .pill {
    font-weight: 600;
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
    border-radius: var(--radius-sm);
    background: var(--surface-2);
    padding: 8px 12px;
  }

  .label {
    margin: 0 0 4px;
    font-size: 11.5px;
    font-weight: 600;
    text-transform: uppercase;
    letter-spacing: 0.05em;
  }

  textarea {
    background: var(--bg);
  }

  footer {
    padding-top: 2px;
  }

  /* Accept and dismiss are one choice, so they read as one control. */
  .segmented {
    display: inline-flex;
  }

  .segmented button {
    border-radius: 0;
  }

  .segmented button:first-child {
    border-radius: var(--radius-sm) 0 0 var(--radius-sm);
  }

  .segmented button:last-child {
    border-radius: 0 var(--radius-sm) var(--radius-sm) 0;
    margin-left: -1px;
  }

  .reading {
    justify-self: start;
  }

  .reading button[aria-pressed='true'] {
    position: relative;
    border-color: var(--muted);
    background: var(--surface-2);
    font-weight: 600;
  }

  .accept[aria-pressed='true'] {
    position: relative;
    border-color: var(--ok);
    background: var(--ok-bg);
    color: var(--ok);
    font-weight: 600;
  }

  .dismiss[aria-pressed='true'] {
    position: relative;
    border-color: var(--muted);
    background: var(--surface-2);
    font-weight: 600;
  }
</style>
