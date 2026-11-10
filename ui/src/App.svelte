<script lang="ts">
  import InboxView from './features/inbox/InboxView.svelte';
  import { commands, type AppInfo } from './lib/bindings';
  import { t } from './lib/i18n';

  let info = $state<AppInfo | null>(null);
  let failed = $state(false);

  $effect(() => {
    commands
      .appInfo()
      .then((value) => (info = value))
      .catch(() => (failed = true));
  });
</script>

<main>
  <InboxView />
  <footer>
    {#if info}
      {t('appName')} · {t('versionLabel')} {info.version}
    {:else if failed}
      {t('loadError')}
    {/if}
  </footer>
</main>

<style>
  main {
    display: grid;
    grid-template-rows: 1fr auto;
    height: 100%;
  }

  footer {
    min-height: 1.5em;
    padding: 6px 12px;
    border-top: 1px solid var(--border);
    color: var(--muted);
    font-size: 12px;
  }
</style>
