<script lang="ts">
  import { formatAge } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { reviewStateKey } from '../../lib/i18n/labels';
  import type { InboxItem, RunId } from '../../lib/types';

  type Props = {
    item: InboxItem;
    now: number;
    /// The row a notification pointed at.
    highlighted: boolean;
    onreview: (url: string) => void;
    onopen: (url: string) => void;
    onrun: (runId: RunId) => void;
    onhide: (prId: string, hidden: boolean) => void;
  };
  const { item, now, highlighted, onreview, onopen, onrun, onhide }: Props = $props();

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
    const state = t(reviewStateKey[status.state]);
    return status.kind === 'reviewed' ? `${t('reviewDone')}: ${state}` : `${t('reviewThenUpdated')} (${state})`;
  });
  const commitsText = $derived.by(() => {
    const after = item.commitsAfter;
    if (!after) {
      return null;
    }
    if (after.kind === 'rewritten') {
      return t('commitsRewritten');
    }
    return `+${after.count}${after.kind === 'atLeast' ? '+' : ''} ${t('commitsAfter')}`;
  });
  const diffText = $derived.by(() => {
    const diff = item.smartDiff;
    if (!diff) {
      return null;
    }
    const parts = [`${t('diffCore')} ${diff.core}`, `${t('diffWiring')} ${diff.wiring}`, `${t('diffBoilerplate')} ${diff.boilerplate}`];
    return parts.join(' · ');
  });
</script>

<li class:hidden={item.hidden} class:highlighted bind:this={row}>
  <div class="main">
    <p class="title">{item.title}</p>
    <p class="meta">
      {item.pr.owner}/{item.pr.repo} #{item.pr.number} · {item.author} · {formatAge(item.updatedAt, now)} · +{item.additions}/-{item.deletions}
      · {item.changedFiles}
      {t('rowFiles')}
    </p>
    <p class="tags">
      {#if item.reviewable}<span class="tag">{reviewText}</span>{/if}
      {#if commitsText}<span class="tag strong">{commitsText}</span>{/if}
      {#if diffText}
        <span class="tag">{diffText}</span>
        {#if item.smartDiff?.large}<span class="tag strong">{t('diffLarge')}</span>{/if}
      {/if}
      {#if item.reRequested}<span class="tag strong">{t('rowReRequested')}</span>{/if}
      {#if item.isDraft}<span class="tag">{t('rowDraft')}</span>{/if}
      {#if item.hidden}<span class="tag">{t('rowHidden')}</span>{/if}
      {#if item.agentRun}
        {@const runId = item.agentRun}
        <button type="button" class="tag link" onclick={() => onrun(runId)}>{t('rowAgentRun')}</button>
      {/if}
    </p>
  </div>
  <div class="actions">
    {#if item.reviewable}
      <button type="button" class="primary" onclick={() => onreview(item.url)}>{t('rowReview')}</button>
    {/if}
    <button type="button" onclick={() => onopen(item.url)}>{t('rowOpen')}</button>
    {#if item.reviewable}
      <button type="button" onclick={() => onhide(item.id, !item.hidden)}>
        {item.hidden ? t('rowShow') : t('rowHide')}
      </button>
    {/if}
  </div>
</li>

<style>
  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 12px;
    align-items: center;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 8px 12px;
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
    gap: 2px;
  }

  p {
    margin: 0;
  }

  .title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    color: var(--muted);
    font-size: 12px;
  }

  .tags {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    font-size: 11px;
  }

  .tag {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0 7px;
    color: var(--muted);
    background: none;
    font-size: 11px;
  }

  .strong {
    color: var(--accent);
    border-color: var(--accent);
  }

  .link {
    color: var(--ok);
    border-color: var(--ok);
  }

  .actions {
    display: flex;
    gap: 6px;
    flex-wrap: wrap;
    justify-content: flex-end;
  }

  .actions button {
    padding: 4px 8px;
    font-size: 12px;
  }
</style>
