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
  import Icon, { type IconName } from './shared/components/Icon.svelte';
  import { tip } from './shared/actions/tooltip';

  type Page = 'pullRequests' | 'reviews' | 'settings';
  type NavItem = { page: Page; label: MessageKey; count: number; icon: IconName; hint?: MessageKey };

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
    { page: 'pullRequests', label: 'navPullRequests', count: inbox.inbox?.badge ?? 0, icon: 'pullRequest', hint: 'navPullRequestsHint' },
    { page: 'reviews', label: 'navReviews', count: waitingReviews, icon: 'reviews', hint: 'navReviewsHint' },
    { page: 'settings', label: 'navSettings', count: 0, icon: 'settings' },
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
    <p class="brand"><span class="mark" aria-hidden="true"><Icon name="pullRequest" size={13} /></span>{t('appName')}</p>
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
            <Icon name={item.icon} />
            <span class="label">{t(item.label)}</span>
            {#if item.count > 0}<span class="count" use:tip={item.hint ? t(item.hint) : null}>{item.count}</span>{/if}
          </button>
        </li>
      {/each}
    </ul>
    <div class="status">
      {#if inbox.inbox}<p class="account">@{inbox.inbox.viewer}</p>{/if}
      <div class="sync">
        {#if inbox.status?.problem}
          <p class="pill danger">{t('syncProblem')}</p>
        {:else if inbox.status?.syncedAt}
          <p class="hint">{t('syncedAt')} {formatClock(inbox.status.syncedAt)}</p>
        {/if}
        <button
          type="button"
          class="ghost refresh"
          class:spinning={inbox.refreshing}
          onclick={() => inbox.refresh()}
          disabled={inbox.refreshing}
          use:tip={inbox.refreshing ? t('inboxRefreshing') : t('refreshHint')}
          aria-label={inbox.refreshing ? t('inboxRefreshing') : t('inboxRefresh')}
        >
          <Icon name="refresh" size={14} />
        </button>
      </div>
      {#if info}<p class="hint version">{t('versionLabel')} {info.version}</p>{/if}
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
    grid-template-columns: 210px 1fr;
    height: 100%;
  }

  nav {
    display: grid;
    grid-template-rows: auto 1fr auto;
    gap: 18px;
    padding: 18px 10px 14px;
    border-right: 1px solid var(--border);
    background: var(--sidebar);
    min-height: 0;
  }

  .brand {
    display: flex;
    align-items: center;
    gap: 9px;
    font-weight: 700;
    font-size: 15px;
    padding: 0 8px;
  }

  /* The app icon in small: a dark tyre with a yellow sidewall around the pull request mark. */
  .mark {
    display: grid;
    place-items: center;
    width: 24px;
    height: 24px;
    border-radius: 50%;
    background: var(--brand-ink);
    border: 3px solid var(--brand-edge);
    box-shadow: inset 0 0 0 1.5px var(--brand);
    color: var(--brand);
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
    gap: 10px;
    align-items: center;
    border: 0;
    background: none;
    padding: 7px 9px;
    text-align: left;
    color: var(--muted);
  }

  .nav:hover:not(:disabled) {
    color: var(--fg);
  }

  .nav[aria-current='page'] {
    background: var(--hover);
    color: var(--fg);
    font-weight: 600;
  }

  .nav[aria-current='page'] :global(svg) {
    color: var(--accent);
  }

  .label {
    flex: 1;
  }

  .count {
    min-width: 20px;
    text-align: center;
    border-radius: 999px;
    padding: 0 6px;
    font-size: 11.5px;
    font-weight: 650;
    background: var(--accent);
    color: var(--accent-fg);
  }

  .status {
    display: grid;
    gap: 4px;
    padding: 10px 8px 0;
    border-top: 1px solid var(--border);
  }

  .account {
    font-weight: 600;
    font-size: 13px;
  }

  .sync {
    display: flex;
    align-items: center;
    justify-content: space-between;
    gap: 6px;
  }

  .refresh {
    display: grid;
    place-items: center;
    padding: 4px;
  }

  .spinning :global(svg) {
    animation: spin 0.9s linear infinite;
  }

  @keyframes spin {
    to {
      transform: rotate(360deg);
    }
  }

  .version {
    font-size: 11.5px;
  }

  main {
    overflow-y: auto;
    padding: 28px 32px 0;
    min-width: 0;
  }

  /* On a wide window the page sits in the middle instead of hugging the sidebar. */
  main > :global(section) {
    margin-inline: auto;
  }

  /* Bottom room that scrolls away, so a bar stuck to the bottom sits flush. */
  main::after {
    content: '';
    display: block;
    height: 28px;
  }
</style>
