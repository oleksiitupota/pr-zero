<script lang="ts">
  import { tick } from 'svelte';
  import { commands } from '../../lib/bindings';
  import { formatTime } from '../../lib/format';
  import { t, tn, tv } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { checksKey, listKey, stageKey, turnHintKey, turnKey } from '../../lib/i18n/labels';
  import { inbox } from '../../lib/stores/inbox.svelte';
  import { inboxFilter } from '../../lib/stores/inboxFilter.svelte';
  import type { ChecksState, InboxItem, InboxList, PrRef, PrSide, PrStage, RunId, Turn } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import HowItWorks from './HowItWorks.svelte';
  import InboxRow from './InboxRow.svelte';
  import RepoPicker from './RepoPicker.svelte';
  import InfoTip from '../../shared/components/InfoTip.svelte';
  import { tip } from '../../shared/actions/tooltip';

  type Props = { onreview: (url: string) => void; onrun: (runId: RunId) => void; focus: PrRef | null };
  const { onreview, onrun, focus }: Props = $props();

  type ListGroup = { title: MessageKey; side: PrSide; lists: InboxList[] };
  /** Short tab names read as one phrase with their group's title. */
  const GROUPS: ListGroup[] = [
    { title: 'listGroupReview', side: 'review', lists: ['needsMyReview', 'updatedAfterMyReview'] },
    { title: 'listGroupMine', side: 'mine', lists: ['changesRequested', 'readyToMerge'] },
  ];
  /** A list that asks something of me, or everything on one side. */
  type Tab = InboxList | PrSide;
  const STAGES: PrStage[] = ['open', 'draft', 'merged', 'closed'];
  const TURNS: Turn[] = ['mine', 'others', 'approved'];
  const CLOCK_TICK_MS = 60_000;
  /** What each list is, in one sentence, and what an empty one means. */
  const about: Record<Tab, MessageKey> = {
    review: 'aboutAllReview',
    mine: 'aboutAllMine',
    needsMyReview: 'aboutNeedsMyReview',
    updatedAfterMyReview: 'aboutUpdatedAfterMyReview',
    changesRequested: 'aboutChangesRequested',
    readyToMerge: 'aboutReadyToMerge',
  };
  const empty: Record<Tab, MessageKey> = {
    review: 'emptyAll',
    mine: 'emptyAll',
    needsMyReview: 'emptyNeedsMyReview',
    updatedAfterMyReview: 'emptyUpdatedAfterMyReview',
    changesRequested: 'emptyChangesRequested',
    readyToMerge: 'emptyReadyToMerge',
  };

  let active = $state<Tab>('needsMyReview');
  let search = $state('');
  // The finer filters of the overview last until the window closes.
  let author = $state('');
  let label = $state('');
  let idleFrom = $state(0);
  type ChecksChoice = ChecksState | 'none' | '';
  let checks = $state<ChecksChoice>('');
  const CHECKS: ChecksState[] = ['failing', 'running', 'passing'];
  /** The row the keys act on. */
  let current = $state(0);
  let list = $state<HTMLUListElement | null>(null);
  let onlyNotReviewed = $state(false);
  let link = $state('');
  let now = $state(Date.now());

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), CLOCK_TICK_MS);
    return () => clearInterval(timer);
  });

  const items = $derived(inbox.inbox?.items ?? []);
  // A pull request named by a notification: switch to its list and mark its row.
  const focused = $derived(
    focus
      ? items.find(
          (item) => item.pr.owner === focus.owner && item.pr.repo === focus.repo && item.pr.number === focus.number,
        )
      : undefined,
  );
  const overview = $derived(active === 'review' || active === 'mine');
  const onSide = $derived(items.filter((item) => item.side === active));

  /** The chips of the overview: a closed pull request has nobody's turn. */
  function passesChips(item: InboxItem): boolean {
    return inboxFilter.stages[item.stage] && (!isOpen(item) || inboxFilter.turns[item.turn]);
  }

  function isOpen(item: InboxItem): boolean {
    return item.stage === 'open' || item.stage === 'draft';
  }

  function matchesFiner(item: InboxItem): boolean {
    return (
      (author === '' || item.author === author) &&
      (label === '' || item.labels.includes(label)) &&
      item.idleDays >= (idleFrom || 0) &&
      (checks === '' || (item.health.checks ?? 'none') === checks)
    );
  }

  function matchesSearch(item: InboxItem): boolean {
    const wanted = search.trim().toLowerCase();
    const text = `${item.title} ${item.pr.owner}/${item.pr.repo} #${item.pr.number}`.toLowerCase();
    return wanted === '' || text.includes(wanted);
  }

  const authors = $derived([...new Set(onSide.map((item) => item.author))].sort());
  const labels = $derived([...new Set(onSide.flatMap((item) => item.labels))].sort());
  // Another side has other authors and labels: a choice that is gone must not hide everything.
  $effect(() => {
    if (author !== '' && !authors.includes(author)) {
      author = '';
    }
    if (label !== '' && !labels.includes(label)) {
      label = '';
    }
    if (active !== 'mine') {
      checks = '';
    }
  });

  const filtered = $derived(
    overview
      ? onSide.filter(
          (item) => item.id === focused?.id || (passesChips(item) && matchesFiner(item) && matchesSearch(item)),
        )
      : items
          .filter((item) => item.list === active)
          .filter((item) => !(onlyNotReviewed && active === 'needsMyReview') || item.myReview.kind === 'notReviewed'),
  );
  const shown = $derived(
    inboxFilter.oldestFirst ? [...filtered].sort((a, b) => a.updatedAt.localeCompare(b.updatedAt)) : filtered,
  );
  const stats = $derived(inbox.inbox?.stats);
  const queueNext = $derived(inbox.inbox?.queueNext ?? null);

  $effect(() => {
    if (current >= shown.length) {
      current = Math.max(shown.length - 1, 0);
    }
  });

  // Only a key press brings its row into view; opening a tab must not scroll the page.
  function move(step: number) {
    current = Math.min(Math.max(current + step, 0), shown.length - 1);
    void tick().then(() => list?.querySelector('li.current')?.scrollIntoView({ block: 'nearest' }));
  }

  function onkey(event: KeyboardEvent) {
    const target = event.target;
    const typing =
      target instanceof HTMLElement &&
      (target.isContentEditable || ['INPUT', 'TEXTAREA', 'SELECT'].includes(target.tagName));
    // Enter on a focused button presses that button.
    const pressing = event.code === 'Enter' && target instanceof HTMLButtonElement;
    const item = shown[current];
    if (typing || pressing || event.metaKey || event.ctrlKey || event.altKey || !item) {
      return;
    }
    const actions: Record<string, () => void> = {
      KeyJ: () => move(1),
      KeyK: () => move(-1),
      KeyO: () => open(item.url),
      Enter: () => {
        if (item.agentRun) {
          onrun(item.agentRun);
        } else if (item.reviewable) {
          onreview(item.url);
        }
      },
    };
    // The physical key, so the shortcuts work with any keyboard layout.
    const action = actions[event.code];
    if (action) {
      event.preventDefault();
      action();
    }
  }

  let followed: PrRef | null = null;
  $effect(() => {
    if (focused && focus !== followed) {
      followed = focus;
      active = focused.list ?? focused.side;
      onlyNotReviewed = false;
      search = '';
    }
  });

  function count(list: InboxList): number {
    return items.filter((item) => item.list === list && !item.hidden).length;
  }

  function countAll(side: PrSide): number {
    return items.filter((item) => item.side === side && passesChips(item)).length;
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

<svelte:window onkeydown={onkey} />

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
    {#if stats}
      <p class="stats hint">
        <span><strong>{tv('statsWaiting', String(stats.waiting))}</strong></span>
        {#if stats.stale > 0}
          <span class="late" use:tip={t('rowIdleHint')}>{tv('statsStale', String(stats.stale))}</span>
          <span>{tv('statsLongest', String(stats.longestIdleDays))}</span>
        {/if}
        <span>{tv('statsMineWaiting', String(stats.mineWaiting))}</span>
        <label class="filter sort">
          <input
            type="checkbox"
            checked={inboxFilter.oldestFirst}
            onchange={(event) => inboxFilter.setOldestFirst(event.currentTarget.checked)}
          />
          <span>{t('sortOldest')}</span>
        </label>
      </p>
    {/if}
    {#if queueNext}
      {@const next = queueNext}
      <p class="queue hint">
        <span class="pill accent" use:tip={t('queueHint')}>{tv('queueWaiting', String(next.waiting))}</span>
        <span class="next">{t('queueNext')}: <strong>{next.title}</strong></span>
        <button type="button" class="soft" data-stand="queue-next" onclick={() => onreview(next.url)}>
          {t('rowReview')}
        </button>
      </p>
    {/if}
    <div class="tabs" role="tablist">
      {#each GROUPS as group (group.title)}
        <div class="group">
          <span class="group-title">{t(group.title)}</span>
          {#each group.lists as list (list)}
            <button type="button" role="tab" aria-selected={active === list} onclick={() => (active = list)}>
              {t(listKey[list])}
              <span class="count" class:zero={count(list) === 0}>{count(list)}</span>
            </button>
          {/each}
          <button
            type="button"
            role="tab"
            aria-selected={active === group.side}
            data-stand="all-{group.side}"
            onclick={() => (active = group.side)}
          >
            {t('filterAll')}
            <span class="count zero">{countAll(group.side)}</span>
          </button>
        </div>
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
    {#if overview}
      <div class="chips">
        <div class="chip-row" role="group" aria-label={t('filterStage')}>
          <span class="hint">{t('filterStage')}</span>
          {#each STAGES as stage (stage)}
            <button
              type="button"
              class="chip"
              aria-pressed={inboxFilter.stages[stage]}
              use:tip={stage === 'merged' || stage === 'closed' ? t('stageClosedHint') : null}
              onclick={() => inboxFilter.toggleStage(stage)}
            >
              {t(stageKey[stage])} <span class="n">{onSide.filter((item) => item.stage === stage).length}</span>
            </button>
          {/each}
        </div>
        <div class="chip-row" role="group" aria-label={t('filterTurn')}>
          <span class="hint">{t('filterTurn')}</span>
          {#each TURNS as turn (turn)}
            <button
              type="button"
              class="chip"
              aria-pressed={inboxFilter.turns[turn]}
              use:tip={t(turnHintKey[turn])}
              onclick={() => inboxFilter.toggleTurn(turn)}
            >
              {t(turnKey[turn])}
              <span class="n">{onSide.filter((item) => isOpen(item) && item.turn === turn).length}</span>
            </button>
          {/each}
        </div>
        <input
          class="search"
          type="search"
          bind:value={search}
          placeholder={t('allSearch')}
          aria-label={t('allSearch')}
          autocomplete="off"
          spellcheck="false"
        />
      </div>
      <div class="finer hint">
        {#if active === 'review' && authors.length > 1}
          <label>
            <span>{t('filterAuthor')}</span>
            <select bind:value={author}>
              <option value="">{t('filterAny')}</option>
              {#each authors as name (name)}<option value={name}>{name}</option>{/each}
            </select>
          </label>
        {/if}
        {#if labels.length > 0}
          <label>
            <span>{t('filterLabelName')}</span>
            <select bind:value={label}>
              <option value="">{t('filterAny')}</option>
              {#each labels as name (name)}<option value={name}>{name}</option>{/each}
            </select>
          </label>
        {/if}
        <label>
          <span>{t('filterIdle')}</span>
          <input class="days" type="number" min="0" step="1" bind:value={idleFrom} />
        </label>
        {#if active === 'mine'}
          <label>
            <span>{t('filterChecks')}</span>
            <select bind:value={checks}>
              <option value="">{t('filterAny')}</option>
              {#each CHECKS as state (state)}<option value={state}>{t(checksKey[state])}</option>{/each}
              <option value="none">{t('filterChecksNone')}</option>
            </select>
          </label>
        {/if}
      </div>
    {/if}

    {#if !inbox.inbox && !inbox.error}
      <p class="empty hint">{t('inboxLoading')}</p>
    {:else if shown.length === 0}
      <p class="empty">{t(empty[active])}</p>
    {:else}
      <ul bind:this={list}>
        {#each shown as item, index (item.id)}
          <InboxRow
            {item}
            {now}
            {index}
            standing={overview}
            current={index === current}
            {onreview}
            highlighted={item.id === focused?.id}
            onopen={open}
            {onrun}
            onhide={(id, hidden) => inbox.setHidden(id, hidden)}
            onqueue={(id, queued) => inbox.setQueued(id, queued)}
          />
        {/each}
      </ul>
    {/if}

    {#if shown.length > 0}<p class="hint keys">{t('keysHint')}</p>{/if}

    {#if inbox.inbox && inbox.inbox.notShown > 0}
      <p class="hint">{tn('inboxNotShown', inbox.inbox.notShown)}</p>
    {/if}
  </div>
</section>

<style>
  section {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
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
    grid-template-columns: minmax(0, 1fr);
    gap: 10px;
  }

  /* A narrow window wraps whole groups, never single tabs; each group keeps its own baseline. */
  .tabs {
    display: flex;
    flex-wrap: wrap;
    column-gap: 20px;
  }

  .group {
    flex: 1 1 auto;
    display: flex;
    align-items: center;
    gap: 2px;
    border-bottom: 1px solid var(--border);
    white-space: nowrap;
  }

  .group-title {
    margin-right: 6px;
    font-size: 11.5px;
    font-weight: 600;
    letter-spacing: 0.06em;
    text-transform: uppercase;
    color: var(--muted);
  }

  /* One weight in every state, so choosing a tab never shifts the others. */
  .tabs button {
    display: flex;
    align-items: center;
    gap: 6px;
    border: 0;
    border-bottom: 2px solid transparent;
    margin-bottom: -1px;
    border-radius: 0;
    background: none;
    padding: 8px 10px;
    font-weight: 500;
    color: var(--muted);
  }

  .tabs button[aria-selected='true'] {
    color: var(--fg);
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

  .chips {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 18px;
  }

  .chip-row {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 6px;
  }

  .chip {
    padding: 3px 10px;
    border-radius: 999px;
    font-size: 12.5px;
    color: var(--muted);
  }

  .chip[aria-pressed='true'] {
    color: var(--fg);
    border-color: var(--accent);
    background: var(--accent-bg);
    font-weight: 600;
  }

  .n {
    opacity: 0.7;
    margin-left: 2px;
  }

  .search {
    flex: 1 1 220px;
    min-width: 0;
    max-width: 360px;
    margin-left: auto;
  }

  .stats {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 4px 16px;
  }

  .stats strong {
    color: var(--fg);
  }

  .late {
    color: var(--warn);
  }

  .queue {
    display: flex;
    align-items: center;
    gap: 10px;
    min-width: 0;
  }

  .queue .next {
    min-width: 0;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .queue strong {
    color: var(--fg);
  }

  .queue button {
    flex: none;
    padding: 3px 10px;
    font-size: 12.5px;
  }

  .sort {
    margin-left: auto;
  }

  .finer {
    display: flex;
    flex-wrap: wrap;
    align-items: center;
    gap: 8px 16px;
  }

  .finer label {
    display: flex;
    align-items: center;
    gap: 6px;
  }

  .finer select {
    max-width: 200px;
  }

  .days {
    width: 72px;
  }

  .keys {
    font-size: 11.5px;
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
