<script lang="ts">
  import { formatTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { statusKey } from '../../lib/i18n/labels';
  import type { RunId, RunSummary } from '../../lib/types';

  type Props = { runs: RunSummary[]; onopen: (runId: RunId) => void };
  const { runs, onopen }: Props = $props();
</script>

<section>
  <h2>{t('runsTitle')}</h2>
  {#if runs.length === 0}
    <p class="empty">{t('runsEmpty')}</p>
  {:else}
    <ul>
      {#each runs as { run, drift } (run.id)}
        <li>
          <button type="button" class="row" onclick={() => onopen(run.id)}>
            <span class="status {run.status}">{t(statusKey[run.status])}</span>
            <span class="title">
              {run.title}
              {#if drift.kind !== 'current'}<span class="tag">{t('runPrChanged')}</span>{/if}
            </span>
            <span class="meta">{run.pr.owner}/{run.pr.repo} #{run.pr.number} · {formatTime(run.startedAt)}</span>
          </button>
        </li>
      {/each}
    </ul>
  {/if}
</section>

<style>
  section {
    display: grid;
    gap: 8px;
  }

  h2 {
    margin: 0;
    font-size: 15px;
  }

  ul {
    list-style: none;
    margin: 0;
    padding: 0;
    display: grid;
    gap: 4px;
  }

  .row {
    width: 100%;
    display: grid;
    grid-template-columns: 130px 1fr auto;
    gap: 10px;
    align-items: baseline;
    text-align: left;
    background: none;
    border: 1px solid var(--border);
  }

  .tag {
    border: 1px solid var(--danger);
    border-radius: 10px;
    padding: 0 6px;
    font-size: 11px;
    font-weight: 400;
  }

  .title {
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta,
  .empty {
    color: var(--muted);
    font-size: 12px;
    margin: 0;
  }

  .status {
    font-size: 12px;
    font-weight: 600;
  }

  .ready {
    color: var(--ok);
  }

  .invalid,
  .abandoned {
    color: var(--danger);
  }

  .running,
  .preparing {
    color: var(--accent);
  }
</style>
