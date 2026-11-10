<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { formatTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { listKey } from '../../lib/i18n/labels';
  import { inbox } from '../../lib/stores/inbox.svelte';
  import type { InboxList, PrRef, RunId } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import InboxRow from './InboxRow.svelte';

  type Props = { onreview: (url: string) => void; onrun: (runId: RunId) => void; focus: PrRef | null };
  const { onreview, onrun, focus }: Props = $props();

  const LISTS: InboxList[] = ['needsMyReview', 'updatedAfterMyReview', 'changesRequested', 'readyToMerge'];
  const CLOCK_TICK_MS = 60_000;

  let active = $state<InboxList>('needsMyReview');
  let onlyNotReviewed = $state(false);
  let newRepo = $state('');

  async function addRepo(event: SubmitEvent) {
    event.preventDefault();
    if (await inbox.changeRepoList({ kind: 'add', repo: newRepo })) {
      newRepo = '';
    }
  }
  let now = $state(Date.now());

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), CLOCK_TICK_MS);
    return () => clearInterval(timer);
  });

  const items = $derived(inbox.inbox?.items ?? []);
  const shown = $derived(
    items
      .filter((item) => item.list === active)
      .filter((item) => !(onlyNotReviewed && active === 'needsMyReview') || item.myReview.kind === 'notReviewed'),
  );

  // A pull request named by a notification: switch to its list and mark its row.
  const focused = $derived(
    focus
      ? items.find(
          (item) => item.pr.owner === focus.owner && item.pr.repo === focus.repo && item.pr.number === focus.number,
        )
      : undefined,
  );
  let followed: PrRef | null = null;
  $effect(() => {
    if (focused && focus !== followed) {
      followed = focus;
      active = focused.list;
      onlyNotReviewed = false;
    }
  });

  function count(list: InboxList): number {
    return items.filter((item) => item.list === list && !item.hidden).length;
  }

  function open(url: string) {
    void commands.openInBrowser(url);
  }
</script>

<section>
  <header>
    <h2>{t('inboxTitle')}</h2>
    <button type="button" onclick={() => inbox.refresh()} disabled={inbox.refreshing}>
      {inbox.refreshing ? t('inboxRefreshing') : t('inboxRefresh')}
    </button>
  </header>

  {#if inbox.inbox}
    {@const listed = inbox.inbox.reposListed}
    <div class="repos" role="group" aria-label={t('reposTitle')}>
      {#each inbox.inbox.repos as choice (choice.repo)}
        <span class="chip">
          <button
            type="button"
            class="repo"
            aria-pressed={choice.shown}
            title={choice.shown ? t('repoShown') : t('repoMuted')}
            onclick={() => inbox.setRepoShown(choice.repo, !choice.shown)}
          >
            {choice.repo}
            <span class="count">{choice.count}</span>
          </button>
          <button
            type="button"
            class="remove"
            title={t('repoRemove')}
            aria-label={`${t('repoRemove')}: ${choice.repo}`}
            disabled={inbox.refreshing}
            onclick={() => inbox.changeRepoList({ kind: 'remove', repo: choice.repo })}>×</button
          >
        </span>
      {/each}
      <form class="add" onsubmit={addRepo}>
        <input
          type="text"
          bind:value={newRepo}
          placeholder={t('repoAddPlaceholder')}
          aria-label={t('repoAdd')}
          autocomplete="off"
          spellcheck="false"
        />
        <button type="submit" disabled={inbox.refreshing || newRepo.trim() === ''}>{t('repoAdd')}</button>
      </form>
      {#if listed}
        <button type="button" disabled={inbox.refreshing} onclick={() => inbox.changeRepoList({ kind: 'clear' })}>
          {t('reposShowAll')}
        </button>
      {/if}
    </div>
    <p class="hint">{listed ? t('reposListedHint') : t('reposAllHint')}</p>
  {/if}

  <div class="tabs" role="tablist">
    {#each LISTS as list (list)}
      <button type="button" role="tab" aria-selected={active === list} onclick={() => (active = list)}>
        {t(listKey[list])}
        <span class="count">{count(list)}</span>
      </button>
    {/each}
  </div>

  {#if active === 'needsMyReview'}
    <label class="filter">
      <input type="checkbox" bind:checked={onlyNotReviewed} />
      <span>{t('onlyNotReviewed')}</span>
    </label>
  {/if}

  {#if inbox.error}
    <ErrorNotice error={inbox.error} />
  {:else if inbox.status?.problem}
    <p class="hint" role="status">
      {inbox.status.syncedAt ? `${t('inboxStaleSince')} ${formatTime(inbox.status.syncedAt)}` : t('inboxStale')}
    </p>
    <ErrorNotice error={inbox.status.problem} />
  {/if}

  {#if !inbox.inbox && !inbox.error}
    <p class="hint">{t('inboxLoading')}</p>
  {:else if shown.length === 0}
    <p class="hint">{t('inboxEmpty')}</p>
  {:else}
    <ul>
      {#each shown as item (item.id)}
        <InboxRow {item} {now} {onreview} highlighted={item.id === focused?.id} onopen={open} {onrun} onhide={(id, hidden) => inbox.setHidden(id, hidden)} />
      {/each}
    </ul>
  {/if}

  {#if inbox.inbox && inbox.inbox.ssoHiddenOrgs > 0}
    <p class="hint" role="alert">{inbox.inbox.ssoHiddenOrgs} {t('ssoHidden')}</p>
  {/if}

  {#if inbox.inbox && inbox.inbox.notShown > 0}
    <p class="hint">{inbox.inbox.notShown} {t('inboxNotShown')}</p>
  {/if}
</section>

<style>
  .repos {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .repos {
    align-items: center;
  }

  .chip {
    display: inline-flex;
  }

  .repo {
    border-radius: 12px 0 0 12px;
    padding: 2px 8px 2px 10px;
    font-size: 12px;
  }

  .remove {
    border-radius: 0 12px 12px 0;
    border-left: 0;
    padding: 2px 8px;
    font-size: 12px;
  }

  .add {
    display: inline-flex;
    gap: 4px;
  }

  .add input {
    width: 150px;
    font-size: 12px;
    padding: 2px 8px;
  }

  .add button {
    font-size: 12px;
    padding: 2px 8px;
  }

  .repo[aria-pressed='false'] {
    opacity: 0.5;
    text-decoration: line-through;
  }

  section {
    display: grid;
    gap: 10px;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  h2 {
    margin: 0;
    font-size: 15px;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
  }

  .tabs button[aria-selected='true'] {
    border-color: var(--accent);
    font-weight: 600;
  }

  .count {
    margin-left: 4px;
    color: var(--muted);
  }

  .filter {
    display: flex;
    gap: 6px;
    align-items: baseline;
    font-size: 12px;
    color: var(--muted);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 6px;
  }

  .hint {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }
</style>
