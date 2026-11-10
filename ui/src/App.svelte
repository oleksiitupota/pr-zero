<script lang="ts">
  import { commands, events, type AppInfo } from './lib/bindings';
  import { formatClock } from './lib/format';
  import InboxView from './features/inbox/InboxView.svelte';
  import SetupView from './features/onboarding/SetupView.svelte';
  import RunList from './features/run/RunList.svelte';
  import RunView from './features/run/RunView.svelte';
  import SettingsView from './features/settings/SettingsView.svelte';
  import ReviewByUrl, { type ReviewRequest } from './features/start-review/ReviewByUrl.svelte';
  import { t } from './lib/i18n';
  import type { MessageKey } from './lib/i18n/en';
  import { inbox } from './lib/stores/inbox.svelte';
  import { runs } from './lib/stores/runs.svelte';
  import type { PrRef, RunId } from './lib/types';
  import ErrorNotice from './shared/components/ErrorNotice.svelte';

  type Page = 'pullRequests' | 'reviews' | 'settings';
  type NavItem = { page: Page; label: MessageKey; count: number };

  let info = $state<AppInfo | null>(null);
  let page = $state<Page>('pullRequests');
  let openRunId = $state<RunId | null>(null);
  let reviewRequest = $state<ReviewRequest | null>(null);
  let starting = $state(false);
  let focusPr = $state<PrRef | null>(null);
  let showSetup = $state(false);

  // Reviews that wait for a decision of mine.
  const waitingReviews = $derived(
    runs.items.filter(({ run }) => run.status === 'ready' || run.status === 'invalid').length,
  );
  const nav = $derived<NavItem[]>([
    { page: 'pullRequests', label: 'navPullRequests', count: inbox.inbox?.badge ?? 0 },
    { page: 'reviews', label: 'navReviews', count: waitingReviews },
    { page: 'settings', label: 'navSettings', count: 0 },
  ]);

  function go(next: Page) {
    page = next;
    openRunId = null;
    starting = false;
    showSetup = false;
  }

  // A clicked notification names a run or a pull request; go there.
  async function followFocus() {
    const target = await commands.takeFocusTarget();
    if (target?.kind === 'run') {
      open(target.runId);
    } else if (target?.kind === 'pullRequest') {
      go('pullRequests');
      focusPr = target.pr;
    } else if (target?.kind === 'settings') {
      go('settings');
    }
  }

  $effect(() => {
    void commands.appInfo().then((value) => (info = value));
    void runs.refresh();
    void inbox.load();
    void followFocus();
    // The setup screen comes up by itself only when something a review needs is missing.
    void commands.checkEnvironment().then((result) => {
      showSetup = result.status === 'ok' && !result.data.ready;
    });
    const stops = [runs.listen(), inbox.listen(), events.focusRequested.listen(() => void followFocus())];
    return () => stops.forEach((stop) => void stop.then((unlisten) => unlisten()));
  });

  // "Review" on a pull request, or a pasted link, opens the new-review screen.
  function review(url: string) {
    openRunId = null;
    showSetup = false;
    starting = true;
    reviewRequest = { url, nonce: (reviewRequest?.nonce ?? 0) + 1 };
  }

  function open(runId: RunId) {
    starting = false;
    showSetup = false;
    page = 'reviews';
    openRunId = runId;
    void runs.refresh();
  }
</script>

<div class="shell">
  <nav aria-label={t('appName')}>
    <p class="brand">{t('appName')}</p>
    <ul>
      {#each nav as item, index (item.page)}
        <li>
          <button
            type="button"
            class="nav"
            aria-current={page === item.page && !showSetup ? 'page' : undefined}
            data-stand={index === 1 ? 'nav-reviews' : undefined}
            onclick={() => go(item.page)}
          >
            <span>{t(item.label)}</span>
            {#if item.count > 0}<span class="count">{item.count}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
    <div class="status">
      {#if inbox.inbox}<p class="account">@{inbox.inbox.viewer}</p>{/if}
      {#if inbox.status?.problem}
        <p class="pill danger">{t('syncProblem')}</p>
      {:else if inbox.status?.syncedAt}
        <p class="hint">{t('syncedAt')} {formatClock(inbox.status.syncedAt)}</p>
      {/if}
      <button type="button" class="refresh" onclick={() => inbox.refresh()} disabled={inbox.refreshing}>
        {inbox.refreshing ? t('inboxRefreshing') : t('inboxRefresh')}
      </button>
      {#if info}<p class="hint">{t('versionLabel')} {info.version}</p>{/if}
    </div>
  </nav>

  <main>
    {#if showSetup}
      <SetupView onback={() => (showSetup = false)} />
    {:else if starting}
      <ReviewByUrl onopen={open} onback={() => (starting = false)} request={reviewRequest} />
    {:else if openRunId}
      <!-- A different run is a fresh screen: nothing of the previous one may linger. -->
      {#key openRunId}
        <RunView runId={openRunId} onback={() => (openRunId = null)} onreview={review} onopen={open} />
      {/key}
    {:else if page === 'reviews'}
      {#if runs.error}
        <ErrorNotice error={runs.error} />
      {/if}
      <RunList runs={runs.items} onopen={open} onbrowse={() => go('pullRequests')} />
    {:else if page === 'settings'}
      <SettingsView onsetup={() => (showSetup = true)} />
    {:else}
      <InboxView onreview={review} onrun={open} focus={focusPr} />
    {/if}
  </main>
</div>

<style>
  .shell {
    display: grid;
    grid-template-columns: 190px 1fr;
    height: 100%;
  }

  nav {
    display: grid;
    grid-template-rows: auto 1fr auto;
    gap: 14px;
    padding: 16px 10px 12px;
    border-right: 1px solid var(--border);
    background: var(--surface);
    min-height: 0;
  }

  .brand {
    font-weight: 700;
    font-size: 15px;
    padding: 0 8px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 2px;
    align-content: start;
  }

  .nav {
    width: 100%;
    display: flex;
    justify-content: space-between;
    align-items: center;
    border: 0;
    background: none;
    padding: 7px 8px;
    text-align: left;
  }

  .nav[aria-current='page'] {
    background: var(--accent-bg);
    color: var(--accent);
    font-weight: 600;
  }

  .count {
    min-width: 20px;
    text-align: center;
    border-radius: 999px;
    padding: 0 6px;
    font-size: 12px;
    font-weight: 600;
    background: var(--accent);
    color: var(--accent-fg);
  }

  .status {
    display: grid;
    gap: 6px;
    padding: 0 8px;
    justify-items: start;
  }

  .account {
    font-weight: 600;
    font-size: 13px;
  }

  .refresh {
    font-size: 12px;
    padding: 3px 10px;
  }

  main {
    overflow-y: auto;
    padding: 20px 24px 0;
    min-width: 0;
  }

  /* Bottom room that scrolls away, so a bar stuck to the bottom sits flush. */
  main::after {
    content: '';
    display: block;
    height: 28px;
  }
</style>
