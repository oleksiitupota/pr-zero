<script lang="ts">
  import { t } from '../../lib/i18n';
  import { severityKey } from '../../lib/i18n/labels';
  import type { FindingView } from '../../lib/types';
  import DiffSnippet from '../../shared/components/DiffSnippet.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';

  type Props = { item: FindingView };
  const { item }: Props = $props();
  const finding = $derived(item.finding);
  const lines = $derived(
    finding.startLine === finding.endLine ? `${finding.startLine}` : `${finding.startLine}–${finding.endLine}`,
  );
</script>

<article>
  <header>
    <span class="severity {finding.severity}">{t(severityKey[finding.severity])}</span>
    <span class="location">{finding.file}:{lines}</span>
    <span class="roles">{finding.roles.join(', ')}</span>
    {#if finding.samePlace}<span class="tag">{t('samePlace')}</span>{/if}
  </header>
  <h4>{finding.title}</h4>
  {#if item.snippet.length > 0}
    <DiffSnippet lines={item.snippet} />
  {/if}
  <SafeMarkdown source={finding.body} />
  {#if finding.suggestedFix}
    <div class="fix">
      <p class="label">{t('suggestedFix')}</p>
      <SafeMarkdown source={finding.suggestedFix} />
    </div>
  {/if}
</article>

<style>
  article {
    display: grid;
    gap: 8px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
  }

  header {
    display: flex;
    flex-wrap: wrap;
    gap: 8px;
    align-items: baseline;
    font-size: 12px;
  }

  h4 {
    margin: 0;
    font-size: 14px;
  }

  .severity {
    font-weight: 700;
  }

  .CRITICAL {
    color: var(--danger);
  }

  .WARNING {
    color: var(--warn);
  }

  .SUGGESTION {
    color: var(--muted);
  }

  .location {
    font-family: var(--mono);
    overflow-wrap: anywhere;
  }

  .roles,
  .label {
    color: var(--muted);
  }

  .tag {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0 6px;
  }

  .fix {
    border-left: 3px solid var(--border);
    padding-left: 10px;
  }

  .label {
    margin: 0 0 4px;
    font-size: 12px;
  }
</style>
