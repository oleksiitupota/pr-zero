<script lang="ts">
  import { commands } from '../../lib/bindings';
  import { formatElapsed, formatTime, shortSha } from '../../lib/format';
  import { t } from '../../lib/i18n';
  import { invalidKey, previousKey, rejectKey, statusKey } from '../../lib/i18n/labels';
  import { runs } from '../../lib/stores/runs.svelte';
  import type { AppError, ComposeChange, ReviewView, RunId } from '../../lib/types';
  import ErrorNotice from '../../shared/components/ErrorNotice.svelte';
  import SafeMarkdown from '../../shared/components/SafeMarkdown.svelte';
  import ComposePanel from '../compose-review/ComposePanel.svelte';
  import FindingCard from '../compose-review/FindingCard.svelte';

  type Props = {
    runId: RunId;
    onback: () => void;
    onreview: (url: string) => void;
    onopen: (runId: RunId) => void;
  };
  const { runId, onback, onreview, onopen }: Props = $props();

  const CLOCK_TICK_MS = 30_000;

  let view = $state<ReviewView | null>(null);
  let error = $state<AppError | null>(null);
  let copied = $state(false);
  let posting = $state(false);
  let restarting = $state(false);
  let now = $state(Date.now());

  async function load() {
    const result = await commands.loadReview(runId);
    if (result.status === 'ok') {
      view = result.data;
      error = null;
    } else {
      error = result.error;
    }
  }

  // One question to the host per opened review; publishing asks again anyway.
  let driftChecked = false;
  $effect(() => {
    if (view?.canPost && !driftChecked) {
      driftChecked = true;
      void commands.checkDrift(runId).then((result) => {
        if (result.status === 'ok') {
          view = result.data;
        }
      });
    }
  });

  // Reload when the run changes in the background.
  $effect(() => {
    void runs.revision;
    void load();
  });

  $effect(() => {
    const timer = setInterval(() => (now = Date.now()), CLOCK_TICK_MS);
    return () => clearInterval(timer);
  });

  async function markFailed() {
    const result = await commands.abandonRun(runId);
    if (result.status === 'error') {
      error = result.error;
    }
    await Promise.all([load(), runs.refresh()]);
  }

  // Same mode and roles again; the terminal opens for the new run.
  async function restartRun() {
    restarting = true;
    const result = await commands.restartRun(runId);
    restarting = false;
    void runs.refresh();
    if (result.status === 'ok') {
      onopen(result.data.id);
      return;
    }
    error = result.error;
    if (result.error.kind === 'prepareFailed' && result.error.runId) {
      onopen(result.error.runId);
    }
  }

  async function change(update: ComposeChange) {
    const result = await commands.updateCompose(runId, update);
    if (result.status === 'ok') {
      view = result.data;
      error = null;
      return;
    }
    // The refusal means the screen is behind the agent's output: show the current one.
    if (result.error.kind === 'outputChanged') {
      await load();
    }
    error = result.error;
  }

  // Runs only from the click on the post button.
  async function post() {
    if (!view) {
      return;
    }
    posting = true;
    const result = await commands.postReview(runId, view.drift);
    posting = false;
    if (result.status === 'ok') {
      view = result.data;
      error = null;
      void runs.refresh();
      return;
    }
    // The refused attempt has already learned what changed: show it.
    if (result.error.kind === 'prChanged' || result.error.kind === 'outputChanged') {
      await load();
    }
    error = result.error;
  }

  // Gives this run up and opens the start dialog for the same pull request.
  async function restart() {
    if (!view) {
      return;
    }
    const { owner, repo, number } = view.run.pr;
    const result = await commands.abandonRun(runId);
    if (result.status === 'error') {
      error = result.error;
      return;
    }
    void runs.refresh();
    onreview(`https://github.com/${owner}/${repo}/pull/${number}`);
  }

  async function copyRepairMessage(message: string) {
    await navigator.clipboard.writeText(message);
    copied = true;
  }
</script>

<section>
  <button type="button" class="back" onclick={onback}>← {t('back')}</button>

  {#if view}
    {@const run = view.run}
    <header>
      <h2>{run.title}</h2>
      <p class="meta">
        {run.pr.owner}/{run.pr.repo} #{run.pr.number} · {t('reviewedCommit')}
        <code>{shortSha(run.headSha)}</code> · {t('startedAt')}
        {formatTime(run.startedAt)}
      </p>
      <p class="status {run.status}">
        {t(statusKey[run.status])}
        {#if run.status === 'running'}· {t('elapsed')} {formatElapsed(run.startedAt, now)}{/if}
      </p>
      <div class="actions">
        {#if view.active}
          <button type="button" onclick={markFailed}>{t('markFailed')}</button>
        {/if}
        {#if run.status === 'running' || run.status === 'invalid' || run.status === 'abandoned'}
          <button type="button" onclick={restartRun} disabled={restarting}>
            {restarting ? t('restarting') : t('restartRun')}
          </button>
        {/if}
      </div>
    </header>

    {#if run.status === 'running' && !view.finished}
      <p class="hint">{t('runningHint')}</p>
    {/if}

    {#if run.error}
      <div class="block">
        <p class="label">{t('abandonedReason')}</p>
        <pre>{run.error}</pre>
      </div>
    {/if}

    {#if view.invalid.length > 0}
      <div class="block invalid-block" role="alert">
        <h3>{t('invalidTitle')}</h3>
        <ul>
          {#each view.invalid as reason (reason)}<li>{t(invalidKey[reason])}</li>{/each}
        </ul>
        {#if view.repairMessage}
          {@const message = view.repairMessage}
          <button type="button" onclick={() => copyRepairMessage(message)}>
            {copied ? t('copied') : t('copyRepairMessage')}
          </button>
          <p class="hint">{t('repairHint')}</p>
        {/if}
      </div>
    {:else if view.finished}
      {#if view.canPost}
        <ComposePanel {view} {posting} onchange={change} onpost={post} onrestart={restart} />
      {:else}
        <div class="block">
          <h3>{t('summaryTitle')}</h3>
          <SafeMarkdown source={view.summary} />
          {#if run.postedUrl}
            <p class="hint">{t('postedAt')}: <span class="location">{run.postedUrl}</span></p>
          {/if}
        </div>
      {/if}

      {#if view.previous.length > 0}
        <div class="block">
          <h3>{t('previousTitle')} ({view.previous.length})</h3>
          <ul class="previous">
            {#each view.previous as item (item.thread.id)}
              <li>
                <p>
                  <span class="chip {item.status ?? 'none'}">
                    {item.status ? t(previousKey[item.status]) : t('previousNotJudged')}
                  </span>
                  <span class="location">{item.thread.path}{item.thread.line ? `:${item.thread.line}` : ''}</span>
                  {#if item.thread.resolved}<span class="hint">{t('previousResolved')}</span>{/if}
                </p>
                {#if item.note}<p>{item.note}</p>{/if}
                <div class="quote"><SafeMarkdown source={item.thread.body} /></div>
              </li>
            {/each}
          </ul>
        </div>
      {/if}

      <h3>{t('findingsTitle')} ({view.findings.length})</h3>
      {#if view.findings.length === 0}
        <p class="hint">{t('noFindings')}</p>
      {/if}
      {#each view.findings as item (item.finding.id)}
        <FindingCard {item} editable={view.canPost} onchange={change} />
      {/each}

      {#if view.rejected.length > 0}
        <details>
          <summary>{t('rejectedTitle')} ({view.rejected.length})</summary>
          <p class="hint">{t('rejectedHint')}</p>
          <ul>
            {#each view.rejected as rejected, index (index)}
              <li>
                <span class="location">{rejected.file ?? ''}</span>
                {rejected.title ?? t('untitled')} —
                {t(rejectKey[rejected.reason.kind])}{rejected.reason.kind === 'invalidField'
                  ? `: ${rejected.reason.field}`
                  : ''}
              </li>
            {/each}
          </ul>
        </details>
      {/if}
    {/if}
  {/if}

  {#if error}
    <ErrorNotice {error} />
  {/if}
</section>

<style>
  .actions {
    display: flex;
    gap: 8px;
  }

  section {
    display: grid;
    gap: 12px;
  }

  .back {
    justify-self: start;
  }

  header {
    display: grid;
    gap: 4px;
    justify-items: start;
  }

  h2,
  h3 {
    margin: 0;
  }

  h2 {
    font-size: 16px;
  }

  h3 {
    font-size: 14px;
  }

  .meta,
  .hint,
  .label {
    margin: 0;
    color: var(--muted);
    font-size: 12px;
  }

  .status {
    margin: 0;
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

  .block {
    display: grid;
    gap: 6px;
    border: 1px solid var(--border);
    border-radius: 8px;
    padding: 12px;
    justify-items: start;
  }

  .invalid-block {
    border-color: var(--danger);
  }

  pre {
    margin: 0;
    white-space: pre-wrap;
    overflow-wrap: anywhere;
    font-family: var(--mono);
    font-size: 12px;
  }

  ul {
    margin: 0;
    padding-left: 20px;
  }

  code,
  .location {
    font-family: var(--mono);
    font-size: 12px;
  }

  details {
    color: var(--muted);
  }

  .previous {
    list-style: none;
    padding: 0;
    display: grid;
    gap: 10px;
    justify-self: stretch;
  }

  .previous p {
    margin: 0 0 4px;
  }

  .chip {
    border: 1px solid var(--border);
    border-radius: 10px;
    padding: 0 7px;
    font-size: 11px;
    margin-right: 6px;
  }

  .chip.fixed {
    color: var(--ok);
    border-color: var(--ok);
  }

  .chip.not_fixed {
    color: var(--danger);
    border-color: var(--danger);
  }

  .quote {
    border-left: 3px solid var(--border);
    padding-left: 10px;
    color: var(--muted);
  }
</style>
