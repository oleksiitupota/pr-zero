<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { formatAge } from '../../lib/format';
  import { t, tn, tv } from '../../lib/i18n';
  import { listKey, reviewStateKey, turnHintKey } from '../../lib/i18n/labels';
  import type { MessageKey } from '../../lib/i18n/en';
  import type { AppError, InboxItem, RunId } from '../../lib/types';
  import CopyLink from '../../shared/components/CopyLink.svelte';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import Icon from '../../shared/components/Icon.svelte';
  import { appearance } from '../../lib/stores/appearance.svelte';
  import { tip } from '../../shared/actions/tooltip';

  type Props = {
    item: InboxItem;
    now: number;
    index: number;
    /// The row a notification pointed at.
    highlighted: boolean;
    /// In the overview each row says why it is there.
    standing: boolean;
    /// The row the keys act on.
    current: boolean;
    onreview: (url: string) => void;
    onopen: (url: string) => void;
    onrun: (runId: RunId) => void;
    onhide: (prId: string, hidden: boolean) => void;
    onqueue: (prId: string, queued: boolean) => void;
  };
  const { item, now, index, highlighted, standing, current, onreview, onopen, onrun, onhide, onqueue }: Props = $props();

  let row = $state<HTMLLIElement | null>(null);
  let editorError = $state<AppError | null>(null);

  async function openClone() {
    const result = await commands.openCloneInEditor(item.pr);
    editorError = result.status === 'error' ? result.error : null;
  }
  $effect(() => {
    if (highlighted) {
      row?.scrollIntoView({ block: 'nearest' });
    }
  });

  const standingKey = $derived.by((): MessageKey => {
    if (item.list) {
      return listKey[item.list];
    }
    if (item.stage === 'merged') {
      return 'standingMerged';
    }
    if (item.stage === 'closed') {
      return 'standingClosed';
    }
    return item.turn === 'approved' ? 'standingApproved' : 'standingOthers';
  });
  const standingHint = $derived.by(() => {
    if (item.list || item.stage === 'merged' || item.stage === 'closed') {
      return null;
    }
    return t(turnHintKey[item.turn]);
  });
  const reviewText = $derived.by(() => {
    const status = item.myReview;
    if (status.kind === 'notReviewed') {
      return t('reviewNone');
    }
    return t(reviewStateKey[status.state]);
  });
  const commitsText = $derived.by(() => {
    const after = item.commitsAfter;
    if (!after) {
      return item.myReview.kind === 'reviewedThenUpdated' ? t('reviewThenUpdated') : null;
    }
    if (after.kind === 'rewritten') {
      return t('commitsRewritten');
    }
    return tn('commitsAfter', after.count, `${after.count}${after.kind === 'atLeast' ? '+' : ''}`);
  });
</script>

<li class:hidden={item.hidden} class:current class:highlighted class:compact={appearance.compact} bind:this={row}>
  <div class="main">
    <p class="title">{item.title}</p>
    <p class="meta hint">
      <span class="repo">{item.pr.owner}/{item.pr.repo} #{item.pr.number}</span>
      <span>·</span>
      <span>{item.author}</span>
      <span>·</span>
      <span>{formatAge(item.updatedAt, now)}</span>
      <span>·</span>
      <span class="mono stat" use:tip={t('sizeHint')}>
        <span class="added">+{item.additions}</span>
        <span class="removed">−{item.deletions}</span>
      </span>
      <span>{tn('rowFiles', item.changedFiles)}</span>
      {#if item.smartDiff}
        {@const diff = item.smartDiff}
        <span>·</span>
        <span use:tip={t('diffHint')}>
          {diff.core}
          {t('diffCore')} · {diff.wiring}
          {t('diffWiring')} · {diff.boilerplate}
          {t('diffBoilerplate')}
        </span>
      {/if}
    </p>
    <p class="pills">
      {#if standing && (item.list || item.turn !== 'mine')}
        <span class="pill" class:accent={item.list} class:ok={standingKey === 'standingApproved' || standingKey === 'standingMerged'} use:tip={standingHint}>
          {t(standingKey)}
        </span>
      {/if}
      {#if item.reviewable}
        <span class="pill" class:ok={item.myReview.kind === 'reviewed'} use:tip={t('reviewStateHint')}>{reviewText}</span>
      {/if}
      {#if item.stale}
        <span class="pill warn" use:tip={t('rowIdleHint')}>{tv('rowIdle', String(item.idleDays))}</span>
      {/if}
      {#if commitsText}
        <span class="pill accent" use:tip={t('commitsAfterHint')}>
          {commitsText}
          {#if item.linesAfter}
            <span class="mono lines" use:tip={t('linesAfterHint')}>
              +{item.linesAfter.additions} −{item.linesAfter.deletions}
            </span>
          {/if}
        </span>
      {/if}
      {#if item.openThreads && item.openThreads.total > 0}
        {@const threads = item.openThreads}
        <span class="pill" use:tip={t('openThreadsHint')}>{tv('openThreads', String(threads.total))}</span>
        {#each threads.levels as level (level.label)}
          <span class="pill" class:danger={level.blocksMerge} use:tip={t('openThreadsLevelHint')}>
            {level.label}: {level.count}
          </span>
        {/each}
      {/if}
      {#if item.repliesWaiting}
        <span class="pill warn" use:tip={t('rowRepliesHint')}>{tv('rowReplies', String(item.repliesWaiting))}</span>
      {/if}
      {#if item.reRequested}<span class="pill accent" use:tip={t('reRequestedHint')}>{t('rowReRequested')}</span>{/if}
      {#if item.health.checks === 'failing'}
        <span class="pill danger" use:tip={t('checksFailingHint')}>{t('checksFailing')}</span>
      {:else if item.health.checks === 'running'}
        <span class="pill" use:tip={t('checksRunningHint')}>{t('checksRunning')}</span>
      {:else if item.health.checks === 'passing'}
        <span class="pill ok" use:tip={t('checksPassingHint')}>{t('checksPassing')}</span>
      {/if}
      {#if item.health.conflicts}
        <span class="pill danger" use:tip={t('conflictsHint')}>{t('conflicts')}</span>
      {/if}
      {#if item.queued}
        <span class="pill accent" use:tip={t('queueHint')}>{tv('rowQueued', String(item.queued))}</span>
      {/if}
      {#if item.isDraft}<span class="pill" use:tip={t('draftHint')}>{t('rowDraft')}</span>{/if}
      {#if item.hidden}<span class="pill" use:tip={t('hiddenHint')}>{t('rowHidden')}</span>{/if}
      {#if item.smartDiff?.large}<span class="pill warn" use:tip={t('diffLargeHint')}>{t('diffLarge')}</span>{/if}
    </p>
  </div>
  <div class="actions">
    <div class="secondary">
      <button type="button" class="ghost icon" use:tip={t('rowOpen')} aria-label={t('rowOpen')} onclick={() => onopen(item.url)}>
        <Icon name="external" size={15} />
      </button>
      <CopyLink url={item.url} compact />
      {#if item.localClone}
        <button type="button" class="ghost icon" use:tip={`${t('rowOpenClone')}: ${t('rowOpenCloneHint')}`} aria-label={t('rowOpenClone')} onclick={openClone}>
          <Icon name="code" size={15} />
        </button>
      {/if}
      {#if item.queued || (item.reviewable && !item.agentRun)}
        <button
          type="button"
          class="ghost icon"
          class:on={item.queued !== null}
          data-stand="queue-{index}"
          use:tip={item.queued ? t('rowUnqueue') : `${t('rowQueue')}: ${t('queueHint')}`}
          aria-label={item.queued ? t('rowUnqueue') : t('rowQueue')}
          onclick={() => onqueue(item.id, item.queued === null)}
        >
          <Icon name="queue" size={15} />
        </button>
      {/if}
      {#if item.hideable}
        <button
          type="button"
          class="ghost icon"
          class:on={item.hidden}
          use:tip={item.hidden ? t('rowShow') : `${t('rowHide')}: ${t('rowHideHint')}`}
          aria-label={item.hidden ? t('rowShow') : t('rowHide')}
          onclick={() => onhide(item.id, !item.hidden)}
        >
          <Icon name="eyeOff" size={15} />
        </button>
      {/if}
    </div>
    {#if item.agentRun}
      {@const runId = item.agentRun}
      <button type="button" class="primary" use:tip={t('rowContinueHint')} onclick={() => onrun(runId)}>
        {t('rowContinue')}
      </button>
    {:else if item.reviewable}
      <button type="button" class="soft" data-stand="review-{index}" use:tip={t('rowReviewHint')} onclick={() => onreview(item.url)}>
        {t('rowReview')}
      </button>
    {/if}
  </div>
  {#if editorError}
    <div class="row-error"><ErrorNotice error={editorError} /></div>
  {/if}
</li>

<style>
  .row-error {
    grid-column: 1 / -1;
  }
  li {
    display: grid;
    grid-template-columns: 1fr auto;
    gap: 16px;
    align-items: center;
    padding: 12px 16px;
    border-top: 1px solid var(--border);
    transition: background-color var(--ease);
  }

  li:first-child {
    border-top: 0;
  }

  li:hover {
    background: var(--hover);
  }

  .hidden {
    opacity: 0.55;
  }

  .lines {
    font-size: 11px;
    opacity: 0.85;
  }

  /* The row the keys act on. */
  .current {
    box-shadow: inset 3px 0 0 var(--border-strong);
  }

  .highlighted {
    box-shadow: inset 3px 0 0 var(--accent);
    background: var(--accent-bg);
  }

  .main {
    min-width: 0;
    display: grid;
    gap: 3px;
  }

  .title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    gap: 5px;
    align-items: baseline;
  }

  /* A narrow row wraps between the details, never inside one. */
  .meta > span {
    white-space: nowrap;
  }

  .repo {
    color: var(--fg);
    opacity: 0.85;
  }

  .stat {
    display: inline-flex;
    gap: 4px;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .pills:empty {
    display: none;
  }

  /* The main button on top and the icons under it, so the title keeps the row's width. */
  .actions {
    display: flex;
    flex-direction: column-reverse;
    gap: 4px;
    align-items: flex-end;
  }

  .compact .actions {
    flex-direction: row;
    align-items: center;
    gap: 8px;
  }

  .secondary {
    display: flex;
    gap: 2px;
    opacity: 0;
    transition: opacity var(--ease);
  }

  li:hover .secondary,
  li:focus-within .secondary,
  .secondary:has(.on) {
    opacity: 1;
  }

  .icon {
    display: grid;
    place-items: center;
    padding: 6px;
  }

  .icon.on {
    color: var(--accent);
  }

  /* One line per pull request: title, then the details while they fit. */
  .compact {
    padding: 6px 16px;
  }

  .compact .main {
    display: flex;
    align-items: baseline;
    gap: 12px;
    overflow: hidden;
  }

  .compact .title {
    flex: 1 1 45%;
    min-width: 0;
  }

  .compact .meta {
    flex: 0 1 auto;
    min-width: 0;
    flex-wrap: nowrap;
    white-space: nowrap;
    overflow: hidden;
  }

  .compact .pills {
    flex: none;
    flex-wrap: nowrap;
  }

  .compact .actions button {
    padding: 3px 10px;
    font-size: 12.5px;
  }
</style>
