<script lang="ts">
  import { t } from '../../lib/i18n';
  import type { SnippetLine } from '../../lib/types';

  type Props = { lines: SnippetLine[] };
  const { lines }: Props = $props();

  const marker = { added: '+', removed: '-', context: ' ' } as const;
</script>

<div class="snippet" role="img" aria-label={t('diffLabel')}>
  {#each lines as line, index (index)}
    <div class="line {line.kind}" class:highlighted={line.highlighted}>
      <span class="number">{line.newNo ?? ''}</span>
      <span class="marker">{marker[line.kind]}</span>
      <span class="text">{line.text}</span>
    </div>
  {/each}
</div>

<style>
  .snippet {
    font-family: var(--mono);
    font-size: 12px;
    line-height: 1.5;
    border: 1px solid var(--border);
    border-radius: 6px;
    overflow-x: auto;
  }

  .line {
    display: grid;
    grid-template-columns: 44px 16px 1fr;
    white-space: pre;
    border-left: 3px solid transparent;
  }

  .number {
    text-align: right;
    padding-right: 8px;
    color: var(--muted);
    user-select: none;
  }

  .marker {
    color: var(--muted);
    user-select: none;
  }

  .added {
    background: var(--added-bg);
  }

  .removed {
    background: var(--removed-bg);
  }

  .highlighted {
    border-left-color: var(--accent);
  }
</style>
