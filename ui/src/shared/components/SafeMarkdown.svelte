<script lang="ts">
  import { parseMarkdown, type Inline } from './markdown';

  type Props = { source: string };
  const { source }: Props = $props();
  const blocks = $derived(parseMarkdown(source));
</script>

{#snippet inlineRun(inlines: Inline[])}
  {#each inlines as inline, index (index)}
    {#if inline.kind === 'code'}
      <code>{inline.text}</code>
    {:else if inline.kind === 'strong'}
      <strong>{inline.text}</strong>
    {:else if inline.kind === 'emphasis'}
      <em>{inline.text}</em>
    {:else if inline.kind === 'link'}
      <span class="link">{inline.text}</span> <span class="href">({inline.href})</span>
    {:else}
      {inline.text}
    {/if}
  {/each}
{/snippet}

<div class="markdown">
  {#each blocks as block, index (index)}
    {#if block.kind === 'code'}
      <pre><code>{block.text}</code></pre>
    {:else if block.kind === 'heading'}
      <p class="heading">{@render inlineRun(block.inlines)}</p>
    {:else if block.kind === 'list' && block.ordered}
      <ol>
        {#each block.items as item, itemIndex (itemIndex)}<li>{@render inlineRun(item)}</li>{/each}
      </ol>
    {:else if block.kind === 'list'}
      <ul>
        {#each block.items as item, itemIndex (itemIndex)}<li>{@render inlineRun(item)}</li>{/each}
      </ul>
    {:else}
      <p>{@render inlineRun(block.inlines)}</p>
    {/if}
  {/each}
</div>

<style>
  /* A zero-minimum column keeps a long code line from widening the page. */
  .markdown {
    display: grid;
    grid-template-columns: minmax(0, 1fr);
    overflow-wrap: anywhere;
  }

  .markdown :global(p),
  .markdown :global(ul),
  .markdown :global(ol),
  .markdown :global(pre) {
    margin: 0 0 8px;
  }

  .markdown > :global(:last-child) {
    margin-bottom: 0;
  }

  .heading {
    font-weight: 600;
  }

  code {
    font-family: var(--mono);
    font-size: 0.92em;
    background: var(--code-bg);
    padding: 1px 4px;
    border-radius: 4px;
  }

  pre {
    background: var(--code-bg);
    padding: 8px 10px;
    border-radius: 6px;
    overflow-x: auto;
  }

  pre code {
    background: none;
    padding: 0;
  }

  ul,
  ol {
    padding-left: 20px;
  }

  .link {
    text-decoration: underline;
  }

  .href {
    color: var(--muted);
    overflow-wrap: anywhere;
  }
</style>
