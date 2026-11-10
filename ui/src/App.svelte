<script lang="ts">
  import InboxView from './features/inbox/InboxView.svelte';
  import RunList from './features/run/RunList.svelte';
  import RunView from './features/run/RunView.svelte';
  import SetupView from './features/onboarding/SetupView.svelte';
  import SettingsView from './features/settings/SettingsView.svelte';
  import ReviewByUrl, { type ReviewRequest } from './features/start-review/ReviewByUrl.svelte';
  import { commands, events, type AppInfo } from './lib/bindings';
  import { t } from './lib/i18n';
  import { inbox } from './lib/stores/inbox.svelte';
  import { runs } from './lib/stores/runs.svelte';
  import type { PrRef, RunId } from './lib/types';
  import ErrorNotice from './shared/components/ErrorNotice.svelte';

  let info = $state<AppInfo | null>(null);
  let openRunId = $state<RunId | null>(null);
  let reviewRequest = $state<ReviewRequest | null>(null);
  let focusPr = $state<PrRef | null>(null);
  let showSettings = $state(false);
  let showSetup = $state(false);

  // A clicked notification names a run or a pull request; go there.
  async function followFocus() {
    const target = await commands.takeFocusTarget();
    if (target?.kind === 'run') {
      open(target.runId);
    } else if (target?.kind === 'pullRequest') {
      openRunId = null;
      showSettings = false;
      focusPr = target.pr;
    } else if (target?.kind === 'settings') {
      showSettings = true;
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

  // A click on "Review" in the inbox fills the link in and starts the lookup.
  function review(url: string) {
    openRunId = null;
    reviewRequest = { url, nonce: (reviewRequest?.nonce ?? 0) + 1 };
  }

  function open(runId: RunId) {
    openRunId = runId;
    void runs.refresh();
  }
</script>

<main>
  <div class="content">
    {#if showSetup}
      <SetupView onback={() => (showSetup = false)} />
    {:else if showSettings}
      <SettingsView onback={() => (showSettings = false)} onsetup={() => (showSetup = true)} />
    {:else if openRunId}
      <!-- A different run is a fresh screen: nothing of the previous one may linger. -->
      {#key openRunId}
        <RunView runId={openRunId} onback={() => (openRunId = null)} onreview={review} onopen={open} />
      {/key}
    {:else}
      <InboxView onreview={review} onrun={open} focus={focusPr} />
      <ReviewByUrl onopen={open} request={reviewRequest} />
      {#if runs.error}
        <ErrorNotice error={runs.error} />
      {/if}
      <RunList runs={runs.items} onopen={open} />
    {/if}
  </div>
  <footer>
    <span>{#if info}{t('appName')} · {t('versionLabel')} {info.version}{/if}</span>
    <button type="button" class="link" onclick={() => (showSettings = true)}>{t('settingsOpen')}</button>
  </footer>
</main>

<style>
  main {
    display: grid;
    grid-template-rows: 1fr auto;
    height: 100%;
  }

  .content {
    overflow-y: auto;
    padding: 16px;
    display: grid;
    gap: 20px;
    align-content: start;
  }

  footer {
    min-height: 1.5em;
    padding: 6px 12px;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 12px;
    display: flex;
    justify-content: space-between;
    align-items: baseline;
  }

  .link {
    border: 0;
    padding: 0;
    background: none;
    color: var(--muted);
    font-size: 12px;
    text-decoration: underline;
  }
</style>
