<script lang="ts">
  import RunList from './features/run/RunList.svelte';
  import RunView from './features/run/RunView.svelte';
  import ReviewByUrl from './features/start-review/ReviewByUrl.svelte';
  import { commands, type AppInfo } from './lib/bindings';
  import { t } from './lib/i18n';
  import { runs } from './lib/stores/runs.svelte';
  import type { RunId } from './lib/types';
  import ErrorNotice from './shared/components/ErrorNotice.svelte';

  let info = $state<AppInfo | null>(null);
  let openRunId = $state<RunId | null>(null);

  $effect(() => {
    void commands.appInfo().then((value) => (info = value));
    void runs.refresh();
    const stop = runs.listen();
    return () => void stop.then((unlisten) => unlisten());
  });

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
      <ReviewByUrl onopen={open} />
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
