<script lang="ts">
  import InboxView from './features/inbox/InboxView.svelte';
  import RunList from './features/run/RunList.svelte';
  import RunView from './features/run/RunView.svelte';
  import ReviewByUrl, { type ReviewRequest } from './features/start-review/ReviewByUrl.svelte';
  import { commands, type AppInfo } from './lib/bindings';
  import { t } from './lib/i18n';
  import { inbox } from './lib/stores/inbox.svelte';
  import { runs } from './lib/stores/runs.svelte';
  import type { RunId } from './lib/types';
  import ErrorNotice from './shared/components/ErrorNotice.svelte';

  let info = $state<AppInfo | null>(null);
  let openRunId = $state<RunId | null>(null);
  let reviewRequest = $state<ReviewRequest | null>(null);

  $effect(() => {
    void commands.appInfo().then((value) => (info = value));
    void runs.refresh();
    void inbox.load();
    const stops = [runs.listen(), inbox.listen()];
    return () => stops.forEach((stop) => void stop.then((unlisten) => unlisten()));
  });

  // A click on "Review" in the inbox fills the link in and starts the lookup.
  function review(url: string) {
    reviewRequest = { url, nonce: (reviewRequest?.nonce ?? 0) + 1 };
  }

  function open(runId: RunId) {
    openRunId = runId;
    void runs.refresh();
  }
</script>

<main>
  <div class="content">
    {#if openRunId}
      <RunView runId={openRunId} onback={() => (openRunId = null)} />
    {:else}
      <InboxView onreview={review} onrun={open} />
      <ReviewByUrl onopen={open} request={reviewRequest} />
      {#if runs.error}
        <ErrorNotice error={runs.error} />
      {/if}
      <RunList runs={runs.items} onopen={open} />
    {/if}
  </div>
  <footer>
    {#if info}{t('appName')} · {t('versionLabel')} {info.version}{/if}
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
  }
</style>
