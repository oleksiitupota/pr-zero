<script lang="ts">
  import { t } from '../../lib/i18n';
  import { verdictKey } from '../../lib/i18n/labels';
  import type { MessageKey } from '../../lib/i18n/en';
  import type { ComposeChange, Drift, ReviewView, Verdict } from '../../lib/types';

  type Props = {
    view: ReviewView;
    posting: boolean;
    onchange: (change: ComposeChange) => void;
    onpost: () => void;
    onrestart: () => void;
  };
  const { view, posting, onchange, onpost, onrestart }: Props = $props();

  const postKey: Record<Drift['kind'], MessageKey> = {
    current: 'postReview',
    commitsAdded: 'postOnReviewedCommit',
    rewritten: 'postAsOneComment',
  };

  let summary = $state('');
  // Follow the backend unless the user is in the middle of typing.
  $effect(() => {
    summary = view.summary;
  });

  function saveSummary() {
    if (summary !== view.summary) {
      onchange({ kind: 'editSummary', summary });
    }
  }

  function choose(verdict: Verdict) {
    onchange({ kind: 'chooseVerdict', verdict });
  }
</script>

<div class="panel">
  {#if view.outputChanged}
    <div class="drift" role="alert">
      <p class="heading">{t('outputChangedTitle')}</p>
      <p class="hint">{t('outputChangedHint')}</p>
      <div class="post">
        <button type="button" onclick={() => onchange({ kind: 'keepDecisions' })}>{t('keepDecisions')}</button>
        <button type="button" onclick={() => onchange({ kind: 'startOver' })}>{t('startOver')}</button>
      </div>
    </div>
  {/if}

  {#if view.drift.kind !== 'current'}
    <div class="drift" role="alert">
      {#if view.drift.kind === 'commitsAdded'}
        <p class="heading">
          {view.drift.count}{view.drift.orMore ? ` ${t('driftAddedOrMore')}` : ''}
          {t('driftAddedTitle')}
        </p>
        <p class="hint">{t('driftAddedHint')}</p>
      {:else}
        <p class="heading">{t('driftRewrittenTitle')}</p>
        <p class="hint">{t('driftRewrittenHint')}</p>
      {/if}
      <div class="post">
        <button type="button" disabled={posting} onclick={onrestart}>{t('reviewAgain')}</button>
        <span class="hint">{t('reviewAgainHint')}</span>
      </div>
    </div>
  {/if}

  <label>
    <span class="heading">{t('summaryTitle')}</span>
    <textarea bind:value={summary} rows="4" onblur={saveSummary}></textarea>
  </label>

  <fieldset>
    <legend class="heading">{t('verdictTitle')}</legend>
    {#each view.allowedVerdicts as verdict (verdict)}
      <label class="option">
        <input type="radio" name="verdict" checked={view.verdict === verdict} onchange={() => choose(verdict)} />
        <span>{t(verdictKey[verdict])}</span>
        {#if view.suggestedVerdict === verdict}<span class="hint">({t('verdictSuggested')})</span>{/if}
      </label>
    {/each}
  </fieldset>

  {#if view.approveUnchecked}
    <p class="hint">{t('approveReminder')}</p>
  {/if}

  <div class="post">
    <button type="button" class="primary" disabled={posting || view.outputChanged} onclick={onpost}>
      {posting ? t('posting') : t(postKey[view.drift.kind])}
    </button>
    <span class="hint">{view.acceptedCount} {t('acceptedCount')} · {t('postHint')}</span>
  </div>
</div>

<style>
  .panel {
    display: grid;
    gap: 12px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }

  label {
    display: grid;
    gap: 4px;
  }

  .drift {
    display: grid;
    gap: 6px;
    border: 1px solid var(--danger);
    border-radius: 6px;
    padding: 10px;
  }

  .drift p {
    margin: 0;
  }

  .heading {
    font-weight: 600;
    padding: 0;
  }

  textarea {
    font: inherit;
    color: inherit;
    background: var(--bg);
    border: 1px solid var(--border);
    border-radius: 6px;
    padding: 8px;
    resize: vertical;
  }

  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 14px;
    align-items: baseline;
  }

  legend {
    margin-bottom: 4px;
  }

  .option {
    display: flex;
    gap: 6px;
    align-items: baseline;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .post {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: baseline;
  }
</style>
