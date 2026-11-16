<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { formatTime } from '../../lib/format';
  import { t, tn } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { listKey } from '../../lib/i18n/labels';
  import { inbox } from '../../lib/stores/inbox.svelte';
  import type { InboxList, PrRef, RunId } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import HowItWorks from './HowItWorks.svelte';
  import InboxRow from './InboxRow.svelte';
  import RepoPicker from './RepoPicker.svelte';
  import { tip } from '../../shared/actions/tooltip';
  import InfoTip from '../../shared/components/InfoTip.svelte';

  type Props = { onreview: (url: string) => void; onrun: (runId: RunId) => void; focus: PrRef | null };
  const { onreview, onrun, focus }: Props = $props();

  const LISTS: InboxList[] = ['needsMyReview', 'updatedAfterMyReview', 'changesRequested', 'readyToMerge'];
  const CLOCK_TICK_MS = 60_000;
  /** What each list is, in one sentence, and what an empty one means. */
  const about: Record<InboxList, MessageKey> = {
    needsMyReview: 'aboutNeedsMyReview',
    updatedAfterMyReview: 'aboutUpdatedAfterMyReview',
    changesRequested: 'aboutChangesRequested',
    readyToMerge: 'aboutReadyToMerge',
  };
  const empty: Record<InboxList, MessageKey> = {
    needsMyReview: 'emptyNeedsMyReview',
    updatedAfterMyReview: 'emptyUpdatedAfterMyReview',
    changesRequested: 'emptyChangesRequested',
    readyToMerge: 'emptyReadyToMerge',
  };

  let active = $state<InboxList>('needsMyReview');
  let onlyNotReviewed = $state(false);
  let link = $state('');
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

  function reviewLink(event: SubmitEvent) {
    event.preventDefault();
    if (link.trim() !== '') {
      onreview(link.trim());
      link = '';
    }
  }
</script>

<section>
  <header>
    <div>
      <h1 class="page-title">{t('inboxTitle')}</h1>
      <p class="hint">{t('inboxSubtitle')}</p>
    </div>
    {#if inbox.inbox}<RepoPicker />{/if}
  </header>

  <HowItWorks />

  <form class="link card" onsubmit={reviewLink}>
    <label for="pr-link">{t('urlTitle')}</label>
    <input
      id="pr-link"
      type="url"
      bind:value={link}
      placeholder={t('urlPlaceholder')}
      autocomplete="off"
      spellcheck="false"
    />
    <button type="submit" class="primary" disabled={link.trim() === ''}>{t('urlLookup')}</button>
  </form>

  {#if inbox.error}
    <ErrorNotice error={inbox.error} />
  {:else if inbox.status?.problem}
    <div class="notice" role="status">
      <p>
        <strong>
          {inbox.status.syncedAt ? `${t('inboxStaleSince')} ${formatTime(inbox.status.syncedAt)}` : t('inboxStale')}
        </strong>
      </p>
      <ErrorNotice error={inbox.status.problem} />
    </div>
  {/if}

  {#if inbox.inbox && inbox.inbox.ssoHiddenOrgs > 0}
    <p class="notice" role="alert">{tn('ssoHidden', inbox.inbox.ssoHiddenOrgs)}</p>
  {/if}

  <div class="lists">
    <div class="tabs" role="tablist">
      {#each LISTS as list (list)}
        <button
          type="button"
          role="tab"
          aria-selected={active === list}
          use:tip={t(about[list])}
          onclick={() => (active = list)}
        >
          {t(listKey[list])}
          <span class="count" class:zero={count(list) === 0}>{count(list)}</span>
        </button>
      {/each}
    </div>
    <div class="about">
      <p class="hint">{t(about[active])} <InfoTip text={t('rowLegend')} /></p>
      {#if active === 'needsMyReview'}
        <label class="filter hint">
          <input type="checkbox" bind:checked={onlyNotReviewed} />
          <span>{t('onlyNotReviewed')}</span>
        </label>
      {/if}
    </div>

    {#if !inbox.inbox && !inbox.error}
      <p class="empty hint">{t('inboxLoading')}</p>
    {:else if shown.length === 0}
      <p class="empty">{t(empty[active])}</p>
    {:else}
      <ul>
        {#each shown as item, index (item.id)}
          <InboxRow
            {item}
            {now}
            {index}
            {onreview}
            highlighted={item.id === focused?.id}
            onopen={open}
            {onrun}
            onhide={(id, hidden) => inbox.setHidden(id, hidden)}
          />
        {/each}
      </ul>
    {/if}

    {#if inbox.inbox && inbox.inbox.notShown > 0}
      <p class="hint">{tn('inboxNotShown', inbox.inbox.notShown)}</p>
    {/if}
  </div>
</section>

<style>
  section {
    display: grid;
    gap: 16px;
    max-width: 1280px;
  }

  header {
    display: flex;
    justify-content: space-between;
    align-items: flex-start;
    gap: 12px;
  }

  .link {
    display: grid;
    grid-template-columns: auto 1fr auto;
    gap: 12px;
    align-items: center;
    padding: 10px 12px 10px 16px;
  }

  .link label {
    font-weight: 600;
  }

  .lists {
    display: grid;
    gap: 10px;
  }

  .tabs {
    display: flex;
    flex-wrap: wrap;
    gap: 4px;
    border-bottom: 1px solid var(--border);
  }

  .tabs button {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    border-bottom: 2px solid transparent;
    border-radius: 0;
    background: none;
    padding: 8px 10px;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    color: var(--fg);
    font-weight: 600;
    border-bottom-color: var(--accent);
  }

  .tabs button:hover:not(:disabled) {
    background: none;
    color: var(--fg);
  }

  .count {
    min-width: 18px;
    text-align: center;
    border-radius: 999px;
    padding: 0 6px;
    font-size: 12px;
    font-weight: 600;
    background: var(--accent-bg);
    color: var(--accent);
  }

  .count.zero {
    background: var(--surface-2);
    color: var(--muted);
  }

  .about {
    display: flex;
    justify-content: space-between;
    gap: 12px;
    flex-wrap: wrap;
  }

  .filter {
    display: flex;
    gap: 6px;
    align-items: center;
  }

  .filter input {
    padding: 0;
  }

  .empty {
    padding: 28px 12px;
    text-align: center;
    color: var(--muted);
    border: 1px dashed var(--border);
    border-radius: var(--radius);
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    overflow: hidden;
  }
</style>
