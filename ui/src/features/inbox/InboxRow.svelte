<script lang="ts">
  import { formatAge } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { reviewStateKey } from '../../lib/i18n/labels';
  import type { InboxItem, RunId } from '../../lib/types';

  type Props = {
    item: InboxItem;
    now: number;
    index: number;
    /// The row a notification pointed at.
    highlighted: boolean;
    onreview: (url: string) => void;
    onopen: (url: string) => void;
    onrun: (runId: RunId) => void;
    onhide: (prId: string, hidden: boolean) => void;
  };
  const { item, now, index, highlighted, onreview, onopen, onrun, onhide }: Props = $props();

  let row = $state<HTMLLIElement | null>(null);
  $effect(() => {
    if (highlighted) {
      row?.scrollIntoView({ block: 'nearest' });
    }
  });

  const reviewText = $derived.by(() => {
    const status = item.myReview;
    if (status.kind === 'notReviewed') {
      return t('reviewNone');
    }
    return `${t('reviewDone')} ${t(reviewStateKey[status.state])}`;
  });
  const commitsText = $derived.by(() => {
    const after = item.commitsAfter;
    if (!after) {
      return item.myReview.kind === 'reviewedThenUpdated' ? t('reviewThenUpdated') : null;
    }
    if (after.kind === 'rewritten') {
      return t('commitsRewritten');
    }
    return `${after.count}${after.kind === 'atLeast' ? '+' : ''} ${t('commitsAfter')}`;
  });
</script>

<li class="card" class:hidden={item.hidden} class:highlighted bind:this={row}>
  <div class="main">
    <p class="title">{item.title}</p>
    <p class="hint">
      {item.pr.owner}/{item.pr.repo} #{item.pr.number} · {item.author} · {formatAge(item.updatedAt, now)}
    </p>
    <p class="pills">
      {#if item.reviewable}
        <span class="pill" class:ok={item.myReview.kind === 'reviewed'}>{reviewText}</span>
      {/if}
      {#if commitsText}<span class="pill accent">{commitsText}</span>{/if}
      {#if item.reRequested}<span class="pill accent">{t('rowReRequested')}</span>{/if}
      {#if item.isDraft}<span class="pill">{t('rowDraft')}</span>{/if}
      {#if item.hidden}<span class="pill">{t('rowHidden')}</span>{/if}
      <span class="pill" title={t('sizeHint')}>+{item.additions} −{item.deletions} · {item.changedFiles} {t('rowFiles')}</span>
      {#if item.smartDiff}
        {@const diff = item.smartDiff}
        <span class="pill" title={t('diffHint')}>
          {diff.core}
          {t('diffCore')} · {diff.wiring}
          {t('diffWiring')} · {diff.boilerplate}
          {t('diffBoilerplate')}
        </span>
        {#if diff.large}<span class="pill warn" title={t('diffLargeHint')}>{t('diffLarge')}</span>{/if}
      {/if}
    </p>
  </div>
  <div class="actions">
    {#if item.agentRun}
      {@const runId = item.agentRun}
      <button type="button" class="primary" onclick={() => onrun(runId)}>{t('rowContinue')}</button>
    {:else if item.reviewable}
      <button type="button" class="primary" data-stand="review-{index}" onclick={() => onreview(item.url)}>
        {t('rowReview')}
      </button>
    {/if}
    <div class="secondary">
      <button type="button" class="ghost" onclick={() => onopen(item.url)}>{t('rowOpen')}</button>
      {#if item.reviewable}
        <button type="button" class="ghost" title={t('rowHideHint')} onclick={() => onhide(item.id, !item.hidden)}>
          {item.hidden ? t('rowShow') : t('rowHide')}
        </button>
      {/if}
    </div>
  </div>
</li>

<style>
  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 14px;
    align-items: center;
    padding: 12px 14px;
  }

  .hidden {
    opacity: 0.55;
  }

  .highlighted {
    border-color: var(--accent);
    box-shadow: 0 0 0 1px var(--accent);
  }

  .main {
    min-width: 0;
    display: grid;
    gap: 4px;
  }

  .title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    margin-top: 2px;
  }

  .actions {
    display: grid;
    gap: 4px;
    justify-items: end;
  }

  .secondary {
    display: flex;
    gap: 2px;
  }

  .secondary button {
    padding: 2px 8px;
    font-size: 12px;
  }
</style>
