<script lang="ts">
  import { t, tn } from '../../lib/i18n';
  import type { ComposeChange, ReviewView } from '../../lib/types';
  import { tip } from '../../shared/actions/tooltip';

  type Props = {
    view: ReviewView;
    posting: boolean;
    onchange: (change: ComposeChange) => void;
    onrestart: () => void;
  };
  const { view, posting, onchange, onrestart }: Props = $props();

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
</script>

{#if view.outputChanged}
  <div class="notice" role="alert">
    <p><strong>{t('outputChangedTitle')}</strong></p>
    <p class="hint">{t('outputChangedHint')}</p>
    <div class="choices">
      <button type="button" class="primary" onclick={() => onchange({ kind: 'keepDecisions' })}>
        {t('keepDecisions')}
      </button>
      <button type="button" onclick={() => onchange({ kind: 'startOver' })}>{t('startOver')}</button>
    </div>
  </div>
{/if}

{#if view.drift.kind !== 'current'}
  <div class="notice" role="alert">
    {#if view.drift.kind === 'commitsAdded'}
      <p>
        <strong>
          {tn('driftAddedTitle', view.drift.count, `${view.drift.count}${view.drift.orMore ? '+' : ''}`)}
        </strong>
      </p>
      <p class="hint">{t('driftAddedHint')}</p>
    {:else}
      <p><strong>{t('driftRewrittenTitle')}</strong></p>
      <p class="hint">{t('driftRewrittenHint')}</p>
    {/if}
    <div class="choices">
      <button type="button" disabled={posting} onclick={onrestart} use:tip={t('reviewAgainHint')}>
        {t('reviewAgain')}
      </button>
      <span class="hint">{t('driftKeepHint')}</span>
    </div>
  </div>
{/if}

<div class="card summary">
  <label for="review-summary" class="section-title">{t('summaryTitle')}</label>
  <p class="hint">{t('summaryHint')}</p>
  {#if view.summaryTranslation}
    <p class="hint"><strong>{t('findingTranslation')}:</strong> {view.summaryTranslation}</p>
  {/if}
  <textarea id="review-summary" bind:value={summary} rows="3" onblur={saveSummary}></textarea>
</div>

<style>
  .summary {
    display: grid;
    gap: 6px;
  }

  textarea {
    background: var(--bg);
  }

  .choices {
    display: flex;
    flex-wrap: wrap;
    gap: 10px;
    align-items: center;
  }
</style>
