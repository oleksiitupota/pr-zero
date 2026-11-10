<script lang="ts">
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { verdictKey } from '../../lib/i18n/labels';
  import type { ComposeChange, Drift, ReviewView, Verdict } from '../../lib/types';

  type Props = {
    view: ReviewView;
    posting: boolean;
    onchange: (change: ComposeChange) => void;
    onpost: () => void;
  };
  const { view, posting, onchange, onpost }: Props = $props();

  const postKey: Record<Drift['kind'], MessageKey> = {
    current: 'postReview',
    commitsAdded: 'postOnReviewedCommit',
    rewritten: 'postAsOneComment',
  };

  function choose(verdict: Verdict) {
    onchange({ kind: 'chooseVerdict', verdict });
  }
</script>

<div class="bar card">
  <fieldset>
    <legend class="hint">{t('verdictTitle')}</legend>
    {#each view.allowedVerdicts as verdict (verdict)}
      <label class="option" class:chosen={view.verdict === verdict}>
        <input type="radio" name="verdict" checked={view.verdict === verdict} onchange={() => choose(verdict)} />
        <span>{t(verdictKey[verdict])}</span>
        {#if view.suggestedVerdict === verdict}<span class="hint">({t('verdictSuggested')})</span>{/if}
      </label>
    {/each}
  </fieldset>
  <div class="post">
    <span class="hint">
      {#if view.approveUnchecked}{t('approveReminder')}{:else}{view.acceptedCount} {t('acceptedCount')} · {t('postHint')}{/if}
    </span>
    <button type="button" class="primary" disabled={posting || view.outputChanged} onclick={onpost}>
      {posting ? t('posting') : t(postKey[view.drift.kind])}
    </button>
  </div>
</div>

<style>
  .bar {
    position: sticky;
    bottom: 0;
    display: flex;
    justify-content: space-between;
    align-items: center;
    gap: 16px;
    flex-wrap: wrap;
    border-radius: var(--radius) var(--radius) 0 0;
    box-shadow: 0 -6px 20px rgb(0 0 0 / 12%);
  }

  fieldset {
    border: 0;
    margin: 0;
    padding: 0;
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    align-items: center;
  }

  legend {
    float: left;
    padding: 0;
    margin-right: 8px;
  }

  .option {
    display: flex;
    gap: 6px;
    align-items: center;
    padding: 4px 10px;
    border: 1px solid var(--border);
    border-radius: 999px;
    cursor: pointer;
  }

  .option input {
    position: absolute;
    opacity: 0;
    pointer-events: none;
  }

  .option.chosen {
    border-color: var(--accent);
    background: var(--accent-bg);
    color: var(--accent);
    font-weight: 600;
  }

  .post {
    display: flex;
    align-items: center;
    gap: 12px;
    margin-left: auto;
  }
</style>
