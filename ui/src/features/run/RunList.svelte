<script lang="ts">
  import { formatTime } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import type { MessageKey } from '../../lib/i18n/en';
  import { statusKey } from '../../lib/i18n/labels';
  import type { RunId, RunStatus, RunSummary } from '../../lib/types';

  type Props = { runs: RunSummary[]; onopen: (runId: RunId) => void; onbrowse: () => void };
  const { runs, onopen, onbrowse }: Props = $props();

  type Group = { title: MessageKey; hint: MessageKey; statuses: RunStatus[] };
  const GROUPS: Group[] = [
    { title: 'groupNeedsYou', hint: 'groupNeedsYouHint', statuses: ['ready', 'invalid'] },
    { title: 'groupInProgress', hint: 'groupInProgressHint', statuses: ['preparing', 'running'] },
    { title: 'groupFinished', hint: 'groupFinishedHint', statuses: ['posted', 'abandoned'] },
  ];
  /** What to do about a review in each state. */
  const next: Record<RunStatus, MessageKey> = {
    preparing: 'nextPreparing',
    running: 'nextRunning',
    ready: 'nextReady',
    invalid: 'nextInvalid',
    posted: 'nextPosted',
    abandoned: 'nextAbandoned',
  };
  const tone: Record<RunStatus, string> = {
    preparing: 'accent',
    running: 'accent',
    ready: 'ok',
    invalid: 'warn',
    posted: '',
    abandoned: '',
  };
</script>

<section>
  <div>
    <h1 class="page-title">{t('runsTitle')}</h1>
    <p class="hint">{t('runsSubtitle')}</p>
  </div>

  {#if runs.length === 0}
    <div class="empty card">
      <p>{t('runsEmpty')}</p>
      <button type="button" class="primary" onclick={onbrowse}>{t('runsBrowse')}</button>
    </div>
  {/if}

  {#each GROUPS as group (group.title)}
    {@const items = runs.filter(({ run }) => group.statuses.includes(run.status))}
    {#if items.length > 0}
      <div class="group">
        <p class="section-title">{t(group.title)} · {items.length}</p>
        <p class="hint">{t(group.hint)}</p>
        <ul>
          {#each items as { run, drift } (run.id)}
            <li>
              <button type="button" class="row" onclick={() => onopen(run.id)}>
                <span class="main">
                  <span class="title">{run.title}</span>
                  <span class="hint meta">
                    <span>{run.pr.owner}/{run.pr.repo} #{run.pr.number}</span>
                    <span>·</span>
                    <span>{t('startedAt')} {formatTime(run.startedAt)}</span>
                  </span>
                </span>
                <span class="state">
                  <span class="pills">
                    <span class="pill {tone[run.status]}">{t(statusKey[run.status])}</span>
                    {#if drift.kind !== 'current'}<span class="pill warn">{t('runPrChanged')}</span>{/if}
                  </span>
                  <span class="hint next">{t(next[run.status])}</span>
                </span>
                <span class="chevron" aria-hidden="true">›</span>
              </button>
            </li>
          {/each}
        </ul>
      </div>
    {/if}
  {/each}
</section>

<style>
  section {
    display: grid;
    gap: 18px;
    max-width: 1280px;
  }

  .empty {
    display: grid;
    gap: 10px;
    justify-items: start;
  }

  .group {
    display: grid;
    gap: 6px;
  }

  ul {
    list-style: none;
    margin: 4px 0 0;
    padding: 0;
    background: var(--surface);
    border: 1px solid var(--border);
    border-radius: var(--radius);
    box-shadow: var(--shadow);
    overflow: hidden;
  }

  li + li {
    border-top: 1px solid var(--border);
  }

  .row {
    width: 100%;
    display: grid;
    grid-template-columns: 1fr auto auto;
    gap: 14px;
    align-items: center;
    text-align: left;
    padding: 12px 16px;
    border: 0;
    border-radius: 0;
    background: none;
  }

  .row:focus-visible {
    outline-offset: -2px;
  }

  .chevron {
    color: var(--muted);
    font-size: 18px;
    line-height: 1;
    margin-left: 4px;
  }

  .main {
    display: grid;
    gap: 2px;
    min-width: 0;
  }

  .title {
    font-weight: 600;
    overflow: hidden;
    text-overflow: ellipsis;
    white-space: nowrap;
  }

  .meta {
    display: flex;
    flex-wrap: wrap;
    column-gap: 5px;
  }

  /* A narrow row wraps between the details, never inside a date. */
  .meta > span {
    white-space: nowrap;
  }

  /* The state over its next step, in a column narrow enough to leave the title room. */
  .state {
    display: grid;
    gap: 3px;
    justify-items: end;
    max-width: 260px;
    text-align: right;
  }

  .pills {
    display: flex;
    flex-wrap: wrap;
    gap: 6px;
    justify-content: flex-end;
  }
</style>
